#include "../../../shared/gemma_prompt.h"
#include <jni.h>
#include <ggml.h>
#include <llama.h>

#include <algorithm>
#include <array>
#include <atomic>
#include <chrono>
#include <cstdio>
#include <memory>
#include <mutex>
#include <stdexcept>
#include <string>
#include <vector>

namespace {
using Clock = std::chrono::steady_clock;
using Model = std::unique_ptr<llama_model, decltype(&llama_model_free)>;
std::mutex model_mutex;
Model model(nullptr, llama_model_free);
std::string loaded_path;
std::once_flag backend;
std::atomic_bool cancelled{false};

struct Run {
    JNIEnv *env;
    jobject plugin;
    jmethodID publish;
    Clock::time_point deadline = Clock::now() + std::chrono::minutes(10);

    bool stopped() const {
        return Clock::now() >= deadline || cancelled.load(std::memory_order_relaxed);
    }

    void emit(const char *bytes, int size) const {
        jbyteArray next = env->NewByteArray(size);
        if (next == nullptr) {
            cancelled.store(true, std::memory_order_relaxed);
            return;
        }
        env->SetByteArrayRegion(next, 0, size, reinterpret_cast<const jbyte *>(bytes));
        if (!env->ExceptionCheck()) {
            env->CallVoidMethod(plugin, publish, next);
        }
        env->DeleteLocalRef(next);
        if (env->ExceptionCheck()) {
            cancelled.store(true, std::memory_order_relaxed);
        }
    }
};

std::string string_bytes(JNIEnv *env, jbyteArray input) {
    const int size = env->GetArrayLength(input);
    if (size <= 0 || size > 32 * 1024) {
        throw std::runtime_error("Prompt is outside the native input limit");
    }
    std::string result(size, '\0');
    env->GetByteArrayRegion(input, 0, size, reinterpret_cast<jbyte *>(result.data()));
    return result;
}

enum class GenerationEnd { finished, stopped, limit };

GenerationEnd generate(Run &run, const char *path, const std::string &input_prompt, int threads, int limit, bool creative) {
    const auto prompt = gemma_prompt(input_prompt);
    std::lock_guard<std::mutex> lock(model_mutex);
    if (run.stopped()) {
        return GenerationEnd::stopped;
    }
    std::call_once(backend, [] {
        llama_log_set([](ggml_log_level level, const char *message, void *) {
            if (level >= GGML_LOG_LEVEL_WARN) {
                std::fputs(message, stderr);
            }
        }, nullptr);
        llama_backend_init();
    });
    if (!model || loaded_path != path) {
        model.reset();
        auto config = llama_model_default_params();
        config.n_gpu_layers = 0;
        config.load_mode = LLAMA_LOAD_MODE_MMAP;
        config.progress_callback = [](float, void *data) {
            return !static_cast<Run *>(data)->stopped();
        };
        config.progress_callback_user_data = &run;
        model.reset(llama_model_load_from_file(path, config));
        loaded_path = path;
        if (!model) {
            if (run.stopped()) {
                return GenerationEnd::stopped;
            }
            throw std::runtime_error("Unable to load the bundled Gemma model");
        }
    }

    const auto *vocab = llama_model_get_vocab(model.get());
    constexpr int context_size = 6144;
    std::vector<llama_token> tokens(context_size - limit);
    const int count = llama_tokenize(vocab, prompt.data(), prompt.size(), tokens.data(), tokens.size(), true, true);
    if (count <= 0) {
        throw std::runtime_error("The prompt is too long for the local model. Shorten the question.");
    }

    auto config = llama_context_default_params();
    // Size the KV cache for this turn while preserving the full long-form budget.
    config.n_ctx = std::min(context_size, ((count + limit + 255) / 256) * 256);
    config.n_batch = 256;
    config.n_ubatch = 256;
    config.n_threads = threads;
    config.n_threads_batch = threads;
    config.abort_callback = [](void *data) { return static_cast<Run *>(data)->stopped(); };
    config.abort_callback_data = &run;
    std::unique_ptr<llama_context, decltype(&llama_free)> ctx(
        llama_init_from_model(model.get(), config), llama_free);
    if (!ctx) {
        throw std::runtime_error("Unable to allocate model context");
    }
    std::unique_ptr<llama_batch_ext, decltype(&llama_batch_ext_free)> batch(
        llama_batch_ext_init(ctx.get()), llama_batch_ext_free);
    std::unique_ptr<llama_sampler, decltype(&llama_sampler_free)> sampler(
        llama_sampler_chain_init(llama_sampler_chain_default_params()), llama_sampler_free);
    if (!batch || !sampler) {
        throw std::runtime_error("Unable to initialize text generation");
    }
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_dry(vocab, 0.8f, 1.75f, 5, 256, nullptr, 0));
    llama_sampler_chain_add(sampler.get(), llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 128, 1.12f, 0.0f, 0.0f));
    if (creative) {
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_k(40));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_top_p(0.85f, 1));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_temp(0.65f));
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_dist(LLAMA_DEFAULT_SEED));
    } else {
        llama_sampler_chain_add(sampler.get(), llama_sampler_init_greedy());
    }
    auto decode = [&](const llama_token *input, int length, llama_pos position, bool output) {
        llama_batch_ext_clear(batch.get());
        for (int i = 0; i < length; ++i) {
            const auto index = llama_batch_ext_add_token(batch.get(), 0, input[i]);
            llama_pos token_position = position + i;
            if (index < 0 || !llama_batch_ext_set_pos(batch.get(), index, &token_position)) {
                throw std::runtime_error("Unable to prepare inference batch");
            }
        }
        if (output && !llama_batch_ext_set_output_logits(batch.get(), length - 1, true)) {
            throw std::runtime_error("Unable to request model logits");
        }
        if (llama_process(ctx.get(), LLAMA_PROCESS_TYPE_DECODE, batch.get()) != 0 && !run.stopped()) {
            throw std::runtime_error("The model could not evaluate the prompt");
        }
    };

    for (int pos = 0; pos < count && !run.stopped(); pos += config.n_batch) {
        const int length = std::min<int>(config.n_batch, count - pos);
        decode(tokens.data() + pos, length, pos, pos + length == count);
    }
    for (int i = 0; i < limit && !run.stopped(); ++i) {
        const llama_token token = llama_sampler_sample(sampler.get(), ctx.get(), -1);
        if (llama_vocab_is_eog(vocab, token)) {
            return GenerationEnd::finished;
        }
        std::array<char, 1024> piece{};
        const int size = llama_token_to_piece(vocab, token, piece.data(), piece.size(), 0, false);
        if (size < 0) {
            throw std::runtime_error("The model produced an oversized token");
        }
        if (size > 0) {
            run.emit(piece.data(), size);
        }
        if (i + 1 < limit && !run.stopped()) {
            decode(&token, 1, count + i, true);
        }
    }
    return run.stopped() ? GenerationEnd::stopped : GenerationEnd::limit;
}
} // namespace

extern "C" JNIEXPORT jint JNICALL
Java_com_localmind_android_EnginePlugin_nativeRun(
    JNIEnv *env, jobject plugin, jstring path, jbyteArray prompt, jint threads, jint limit, jboolean creative) {
    const jclass type = env->GetObjectClass(plugin);
    const jmethodID publish = env->GetMethodID(type, "publish", "([B)V");
    if (publish == nullptr) {
        return static_cast<jint>(GenerationEnd::stopped);
    }
    const char *path_bytes = env->GetStringUTFChars(path, nullptr);
    if (path_bytes == nullptr) {
        return static_cast<jint>(GenerationEnd::stopped);
    }
    auto end = GenerationEnd::stopped;
    try {
        if (threads < 1 || threads > 4 || limit < 32 || limit > 1536) {
            throw std::runtime_error("Invalid native generation settings");
        }
        Run run{env, plugin, publish};
        end = generate(run, path_bytes, string_bytes(env, prompt), threads, limit, creative == JNI_TRUE);
    } catch (const std::exception &e) {
        if (!env->ExceptionCheck()) {
            env->ThrowNew(env->FindClass("java/lang/IllegalStateException"), e.what());
        }
    }
    env->ReleaseStringUTFChars(path, path_bytes);
    return static_cast<jint>(end);
}

extern "C" JNIEXPORT void JNICALL
Java_com_localmind_android_EnginePlugin_setNativeCancelled(JNIEnv *, jobject, jboolean value) {
    cancelled.store(value == JNI_TRUE, std::memory_order_relaxed);
}
