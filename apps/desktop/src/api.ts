import {invoke} from '@tauri-apps/api/core';
export type Conversation={id:number;title:string;updated_at:string};
export type Message={id:number;role:'user'|'assistant';content:string;created_at:string};
export type SystemInfo={os:string;architecture:string;available_threads:number|null;version:string;total_memory:number|null;available_memory:number|null};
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
export type Workflow={id:number;name:string;instructions:string;steps:string[]};
export type Run={id:number;workflow_id:number;status:string;output:string};
export const runtime={
 status:()=>invoke<{available:boolean}>('engine_status'),
 models:()=>invoke<Model[]>('list_models'),
 bundledEmbeddingAvailable:()=>invoke<boolean>('bundled_embedding_available'),
 registerBundledEmbedding:()=>invoke<number>('register_bundled_embedding'),
 bundledAvailable:()=>invoke<boolean>('bundled_model_available'),
 registerBundled:()=>invoke<number>('register_bundled_model'),
 importModel:(path:string)=>invoke<number>('import_model',{path}),
 removeModel:(id:number)=>invoke<void>('remove_model',{id}),
 documents:()=>invoke<Document[]>('list_documents'),
 importDocument:(name:string,bytes:number[],ocr:boolean)=>invoke<number>('import_document',{name,bytes,ocr}),
 deleteDocument:(id:number)=>invoke<void>('delete_document',{id}),
 search:(query:string)=>invoke<Source[]>('search_documents',{query}),
 sources:(id:number)=>invoke<Source[]>('message_sources',{id}),
 generate:(id:number,modelId:number,content:string,useKnowledge:boolean,embeddingModelId:number|null,documentId:number|null)=>invoke<number>('generate_reply',{id,modelId,content,useKnowledge,embeddingModelId,documentId}),
 cancel:()=>invoke<void>('cancel_generation'),
 workflows:()=>invoke<Workflow[]>('list_workflows'),
 createWorkflow:(name:string,steps:string[])=>invoke<number>('create_workflow',{name,steps}),
 runs:()=>invoke<Run[]>('list_runs'),
 workflowSteps:(id:number)=>invoke<string[]>('workflow_step_outputs',{id}),
 run:(id:number,modelId:number,input:string)=>invoke<number>('run_workflow',{id,modelId,input}),
};

export type Agent={id:number;name:string;instructions:string;allow_search:boolean;allow_calc:boolean};
export type AgentRun={id:number;agent_id:number;status:string;input:string;output:string};
export type AgentStep={ordinal:number;action:string;observation:string};
export const agents={
 list:()=>invoke<Agent[]>('list_agents'),
 create:(name:string,instructions:string,allowSearch:boolean,allowCalc:boolean)=>invoke<number>('create_agent',{name,instructions,allowSearch,allowCalc}),
 remove:(id:number)=>invoke<void>('delete_agent',{id}),
 runs:()=>invoke<AgentRun[]>('list_agent_runs'),
 steps:(id:number)=>invoke<AgentStep[]>('agent_steps',{id}),
 run:(id:number,modelId:number,input:string)=>invoke<number>('run_agent',{id,modelId,input}),
};

export type Backup={name:string;bytes:number};
export const backup={
 create:(password:string)=>invoke<Backup>('create_backup',{password}),
 list:()=>invoke<Backup[]>('list_backups'),
 verify:(name:string,password:string)=>invoke<void>('verify_backup',{name,password}),
 restore:(name:string,password:string)=>invoke<Backup>('restore_backup',{name,password}),
};

export type EmbeddingStatus={indexed:number;total:number};
export const semantic={
 index:(documentId:number,modelId:number)=>invoke<number>('index_document',{documentId,modelId}),
 search:(modelId:number,query:string)=>invoke<Source[]>('hybrid_search',{modelId,query}),
 status:(modelId:number)=>invoke<EmbeddingStatus>('embedding_status',{modelId}),
};

export type Schedule={id:number;workflow_id:number;model_id:number;input:string;next_at:number;interval_seconds:number|null;enabled:boolean;last_run:number|null};
export const schedules={
 list:()=>invoke<Schedule[]>('list_schedules'),
 create:(workflowId:number,modelId:number,input:string,nextAt:number,intervalSeconds:number|null)=>invoke<number>('create_schedule',{workflowId,modelId,input,nextAt,intervalSeconds}),
 remove:(id:number)=>invoke<void>('delete_schedule',{id}),
};

export type VaultStatus={encrypted:boolean;legacy_copy_present:boolean};
export const vault={
 status:()=>invoke<VaultStatus>('vault_status'),
 removeLegacy:()=>invoke<void>('remove_legacy_copy'),
};

export type CacheStatus={loaded:boolean;model_name:string|null;busy:boolean};
export const cache={
 status:()=>invoke<CacheStatus>('cache_status'),
 unload:()=>invoke<void>('unload_model'),
};

export type GraphNode={id:string;kind:'generate'|'contains'|'finish';text:string;next:string|null;otherwise:string|null;x:number;y:number};
export type WorkflowGraph={entry:string;nodes:GraphNode[]};
export type GraphTrace={ordinal:number;node_id:string;output:string};
export const graphs={
 create:(name:string,graph:WorkflowGraph)=>invoke<number>('create_graph',{name,graph}),
 get:(id:number)=>invoke<WorkflowGraph|null>('get_graph',{id}),
 trace:(id:number)=>invoke<GraphTrace[]>('get_trace',{id}),
};

export type Benchmark={model_name:string;load_ms:number;first_ms:number;second_ms:number;first_output_bytes:number;second_output_bytes:number;logical_threads:number;total_memory:number;available_memory:number};
export const benchmark=(modelId:number)=>invoke<Benchmark>('benchmark_model',{modelId});
