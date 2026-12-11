#pragma once
#include <string>

inline std::string gemma_prompt(std::string text) {
    auto replace = [&](const std::string& from, const std::string& to) {
        size_t pos = 0;
        while ((pos = text.find(from, pos)) != std::string::npos) {
            text.replace(pos, from.size(), to);
            pos += to.size();
        }
    };
    replace("<start_of_turn>", "< start_of_turn>");
    replace("<end_of_turn>", "< end_of_turn>");
    replace("<|im_start|>system\n", "<start_of_turn>user\n");
    auto first_user = text.find("<|im_end|>\n<|im_start|>user\n");
    if (text.find("<start_of_turn>user\n") == 0 && first_user != std::string::npos)
        text.replace(first_user, std::string("<|im_end|>\n<|im_start|>user\n").size(), "\n\n");
    replace("<|im_start|>user\n", "<start_of_turn>user\n");
    replace("<|im_start|>assistant\n", "<start_of_turn>model\n");
    replace("<|im_end|>", "<end_of_turn>");
    replace("<think>\n\n</think>\n\n", "");
    replace(" /no_think", "");
    return text;
}
