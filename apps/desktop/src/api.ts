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
