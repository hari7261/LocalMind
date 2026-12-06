import {invoke} from '@tauri-apps/api/core';
export type Conversation={id:number;title:string;updated_at:string};
export type Message={id:number;role:'user'|'assistant';content:string;created_at:string};
export type SystemInfo={os:string;architecture:string;available_threads:number|null;version:string};
export const api={
  list:()=>invoke<Conversation[]>('list_conversations'),
  create:(title:string)=>invoke<number>('create_conversation',{title}),
  rename:(id:number,title:string)=>invoke<void>('rename_conversation',{id,title}),
  messages:(id:number)=>invoke<Message[]>('list_messages',{id}),
  append:(id:number,content:string)=>invoke<void>('append_prompt',{id,content}),
  remove:(id:number)=>invoke<void>('delete_conversation',{id}),
  system:()=>invoke<SystemInfo>('system_info'),
};

export type Model={id:number;name:string;path:string;bytes:number;sha256:string};
export type Document={id:number;name:string};
export type Source={document_name:string;chunk_ordinal:number;excerpt:string};
export type Workflow={id:number;name:string;instructions:string};
export type Run={id:number;workflow_id:number;status:string;output:string};
export const runtime={
 status:()=>invoke<{available:boolean}>('engine_status'),
 models:()=>invoke<Model[]>('list_models'),
 importModel:(path:string)=>invoke<number>('import_model',{path}),
 removeModel:(id:number)=>invoke<void>('remove_model',{id}),
 documents:()=>invoke<Document[]>('list_documents'),
 importDocument:(name:string,content:string)=>invoke<number>('import_document',{name,content}),
 deleteDocument:(id:number)=>invoke<void>('delete_document',{id}),
 search:(query:string)=>invoke<Source[]>('search_documents',{query}),
 sources:(id:number)=>invoke<Source[]>('message_sources',{id}),
 generate:(id:number,modelId:number,content:string,useKnowledge:boolean)=>invoke<number>('generate_reply',{id,modelId,content,useKnowledge}),
 cancel:()=>invoke<void>('cancel_generation'),
 workflows:()=>invoke<Workflow[]>('list_workflows'),
 createWorkflow:(name:string,instructions:string)=>invoke<number>('create_workflow',{name,instructions}),
 runs:()=>invoke<Run[]>('list_runs'),
 run:(id:number,modelId:number,input:string)=>invoke<number>('run_workflow',{id,modelId,input}),
};
