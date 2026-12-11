#include "../../shared/gemma_prompt.h"
// Private binary protocol over inherited pipes. No sockets, shell, or file tools.
#include "llama.h"
#include <algorithm>
#include <array>
#include <cstdint>
#include <cstdio>
#include <cstdlib>
#include <memory>
#include <string>
#include <vector>
#ifdef _WIN32
#include <windows.h>
#include <fcntl.h>
#include <io.h>
#include <sddl.h>
#endif
namespace {
constexpr uint32_t MAX_PROMPT=32768;
constexpr uint32_t CTX=4096;
constexpr uint32_t MAX_NEW=384;
bool read_exact(void* p,size_t n){return n==0||std::fread(p,1,n,stdin)==n;}
bool emit(uint8_t kind,const char* data,size_t n){
 if(n>65536)return false;
 const auto len=static_cast<uint32_t>(n);
 uint8_t hdr[5]={kind,uint8_t(len),uint8_t(len>>8),uint8_t(len>>16),uint8_t(len>>24)};
 return std::fwrite(hdr,1,5,stdout)==5&&(n==0||std::fwrite(data,1,n,stdout)==n)&&std::fflush(stdout)==0;
}
bool error(const std::string& s){return emit(3,s.data(),s.size());}
bool generate(llama_model* model,const std::string& input_prompt,int threads){
 const auto prompt = gemma_prompt(input_prompt);
 const llama_vocab* vocab=llama_model_get_vocab(model);
 int32_t count=-llama_tokenize(vocab,prompt.data(),static_cast<int32_t>(prompt.size()),nullptr,0,true,true);
 if(count<=0||uint32_t(count)+MAX_NEW>=CTX)return error("Prompt exceeds model context budget");
 std::vector<llama_token> tokens(count);
 if(llama_tokenize(vocab,prompt.data(),static_cast<int32_t>(prompt.size()),tokens.data(),count,true,true)!=count)return error("Tokenization failed");
 auto cp=llama_context_default_params();
 cp.n_ctx=CTX;cp.n_batch=CTX;cp.n_ubatch=256;cp.n_threads=threads;cp.n_threads_batch=threads;
 std::unique_ptr<llama_context,decltype(&llama_free)> ctx(llama_init_from_model(model,cp),llama_free);
 if(!ctx)return error("Cannot allocate generation context");
 std::unique_ptr<llama_batch_ext,decltype(&llama_batch_ext_free)> batch(llama_batch_ext_init(ctx.get()),llama_batch_ext_free);
 if(!batch)return error("Cannot allocate token batch");
 auto decode=[&](const llama_token* input,int32_t n,llama_pos pos)->bool{
  llama_batch_ext_clear(batch.get());
  for(int32_t i=0;i<n;++i){
   auto idx=llama_batch_ext_add_token(batch.get(),0,input[i]);
   if(idx<0)return false;
   llama_pos p=pos+i;
   if(!llama_batch_ext_set_pos(batch.get(),idx,&p))return false;
  }
  if(!llama_batch_ext_set_output_logits(batch.get(),n-1,true))return false;
  return llama_process(ctx.get(),LLAMA_PROCESS_TYPE_DECODE,batch.get())==0;
 };
 if(!decode(tokens.data(),count,0))return error("Prompt evaluation failed");
 auto sp=llama_sampler_chain_default_params();
 std::unique_ptr<llama_sampler,decltype(&llama_sampler_free)> sampler(llama_sampler_chain_init(sp),llama_sampler_free);
 if(!sampler)return error("Cannot allocate sampler");
 llama_sampler_chain_add(sampler.get(), llama_sampler_init_dry(vocab, 0.8f, 1.75f, 5, 256, nullptr, 0));
    llama_sampler_chain_add(sampler.get(),llama_sampler_init_penalties(llama_vocab_n_tokens(vocab), 128,1.12f,0.0f,0.0f));
 if(prompt.find("User-selected task: Creative writing.")!=std::string::npos){
  llama_sampler_chain_add(sampler.get(),llama_sampler_init_top_k(40));
  llama_sampler_chain_add(sampler.get(),llama_sampler_init_top_p(0.85f,1));
  llama_sampler_chain_add(sampler.get(),llama_sampler_init_temp(0.65f));
  llama_sampler_chain_add(sampler.get(),llama_sampler_init_dist(LLAMA_DEFAULT_SEED));
 }else{llama_sampler_chain_add(sampler.get(),llama_sampler_init_greedy());}
 for(uint32_t i=0;i<MAX_NEW;++i){
  const auto token=llama_sampler_sample(sampler.get(),ctx.get(),-1);
  if(llama_vocab_is_eog(vocab,token))return emit(2,nullptr,0);
  std::array<char,4096> piece{};
  const int n=llama_token_to_piece(vocab,token,piece.data(),piece.size(),0,false);
  if(n<0||size_t(n)>piece.size())return error("Token output exceeds limit");
  if(n>0&&!emit(1,piece.data(),n))return false;
  if(i+1<MAX_NEW&&!decode(&token,1,count+static_cast<llama_pos>(i)))return error("Generation decode failed");
 }
 return emit(5,nullptr,0);
}
#ifdef _WIN32
bool lockdown(){
 HANDLE token=nullptr;
 if(!OpenProcessToken(GetCurrentProcess(),TOKEN_ADJUST_DEFAULT|TOKEN_QUERY,&token))return false;
 PSID sid=nullptr;
 if(!ConvertStringSidToSidW(L"S-1-16-4096",&sid)){CloseHandle(token);return false;}
 TOKEN_MANDATORY_LABEL label{};label.Label.Sid=sid;label.Label.Attributes=SE_GROUP_INTEGRITY;
 const BOOL lowered=SetTokenInformation(token,TokenIntegrityLevel,&label,sizeof(label)+GetLengthSid(sid));
 LocalFree(sid);CloseHandle(token);
 if(!lowered)return false;
 PROCESS_MITIGATION_EXTENSION_POINT_DISABLE_POLICY ext{};ext.DisableExtensionPoints=1;
 PROCESS_MITIGATION_CHILD_PROCESS_POLICY child{};child.NoChildProcessCreation=1;
 return SetProcessMitigationPolicy(ProcessExtensionPointDisablePolicy,&ext,sizeof(ext))&&SetProcessMitigationPolicy(ProcessChildProcessPolicy,&child,sizeof(child));
}
#endif
bool embedding(llama_model* model,const std::string& text,int threads){
 const llama_vocab* vocab=llama_model_get_vocab(model);
 const int max_ctx=std::clamp(llama_model_n_ctx_train(model),1,4096);
 const int32_t count=-llama_tokenize(vocab,text.data(),static_cast<int32_t>(text.size()),nullptr,0,true,false);
 if(count<=0||count>max_ctx)return error("Embedding input exceeds model context");
 std::vector<llama_token> tokens(count);
 if(llama_tokenize(vocab,text.data(),static_cast<int32_t>(text.size()),tokens.data(),count,true,false)!=count)return error("Embedding tokenization failed");
 auto cp=llama_context_default_params();cp.n_ctx=max_ctx;cp.n_batch=max_ctx;cp.n_ubatch=max_ctx;cp.n_threads=threads;cp.n_threads_batch=threads;cp.embeddings=true;cp.pooling_type=LLAMA_POOLING_TYPE_UNSPECIFIED;
 std::unique_ptr<llama_context,decltype(&llama_free)> ctx(llama_init_from_model(model,cp),llama_free);
 if(!ctx)return error("Cannot allocate embedding context");
 const auto pooling=llama_pooling_type(ctx.get());
 if(pooling==LLAMA_POOLING_TYPE_NONE||pooling==LLAMA_POOLING_TYPE_RANK)return error("Model does not provide pooled sentence embeddings");
 std::unique_ptr<llama_batch_ext,decltype(&llama_batch_ext_free)> batch(llama_batch_ext_init(ctx.get()),llama_batch_ext_free);
 if(!batch)return error("Cannot allocate embedding batch");
 for(int32_t i=0;i<count;++i){
  auto idx=llama_batch_ext_add_token(batch.get(),0,tokens[i]);llama_pos p=i;
  if(idx<0||!llama_batch_ext_set_pos(batch.get(),idx,&p)||!llama_batch_ext_set_output_embd(batch.get(),idx,true))return error("Cannot populate embedding batch");
 }
 if(llama_process(ctx.get(),llama_model_has_encoder(model)?LLAMA_PROCESS_TYPE_ENCODE:LLAMA_PROCESS_TYPE_DECODE,batch.get())!=0)return error("Embedding evaluation failed");
 const float* values=llama_get_embeddings_seq(ctx.get(),0);
 const int32_t n=llama_model_n_embd_out(model);
 if(!values||n<=0||n>4096)return error("Invalid embedding dimensions");
 static_assert(sizeof(float)==4,"Expected IEEE float32");
 return emit(4,reinterpret_cast<const char*>(values),size_t(n)*4)&&emit(2,nullptr,0);
}
int run(const std::string& path,int threads,bool embed){
#ifdef _WIN32
 _setmode(_fileno(stdin),_O_BINARY);_setmode(_fileno(stdout),_O_BINARY);
 if(!lockdown()){error("Cannot establish worker security policy");return 7;}
#endif
 llama_backend_init();
 int result=0;
 {
  auto mp=llama_model_default_params();mp.n_gpu_layers=0;mp.load_mode=LLAMA_LOAD_MODE_MMAP;
  std::unique_ptr<llama_model,decltype(&llama_model_free)> model(llama_model_load_from_file(path.c_str(),mp),llama_model_free);
  if(!model||(!embed&&(llama_model_has_encoder(model.get())||!llama_model_has_decoder(model.get())))){error("Cannot load supported decoder model");result=2;}
  else if(!emit(0,nullptr,0)){result=3;}
  else {
   while(true){
    uint8_t hdr[4];
    if(!read_exact(hdr,4))break;
    uint32_t len=uint32_t(hdr[0])|(uint32_t(hdr[1])<<8)|(uint32_t(hdr[2])<<16)|(uint32_t(hdr[3])<<24);
    if(len==0||len>MAX_PROMPT){error("Invalid prompt frame");result=4;break;}
    std::string prompt(len,'\0');
    if(!read_exact(prompt.data(),len)){result=5;break;}
    if(!(embed?embedding(model.get(),prompt,threads):generate(model.get(),prompt,threads))){result=6;break;}
   }
  }
 }
 llama_backend_free();return result;
}
}
#ifdef _WIN32
int wmain(int argc,wchar_t** argv){
 if(argc!=3&&argc!=4)return 1;
 const int n=WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,argv[1],-1,nullptr,0,nullptr,nullptr);
 if(n<=1)return 1;
 std::string path(n,'\0');
 if(!WideCharToMultiByte(CP_UTF8,WC_ERR_INVALID_CHARS,argv[1],-1,path.data(),n,nullptr,nullptr))return 1;
 path.pop_back();
 return run(path,std::clamp(_wtoi(argv[2]),1,4),argc==4&&std::wstring(argv[3])==L"--embed");
}
#else
int main(int argc,char** argv){if(argc!=3&&argc!=4)return 1;return run(argv[1],std::clamp(std::atoi(argv[2]),1,4),argc==4&&std::string(argv[3])=="--embed");}
#endif
