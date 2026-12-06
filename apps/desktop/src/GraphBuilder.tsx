import {useState} from 'react';
import {motion} from 'framer-motion';
import {Button} from '@/components/ui/button';
import {Card} from '@/components/ui/card';
import {Input} from '@/components/ui/input';
import {Textarea} from '@/components/ui/textarea';
import {graphs,type GraphNode,type WorkflowGraph,type GraphTrace} from './api';
export function GraphBuilder({busy,onSaved}:{busy:boolean;onSaved:()=>Promise<void>}){
 const [name,setName]=useState(''),[nodes,setNodes]=useState<GraphNode[]>([]),[entry,setEntry]=useState(''),[error,setError]=useState(''),[saving,setSaving]=useState(false);
 const disabled=busy||saving;
 function update(id:string,patch:Partial<GraphNode>){setNodes(old=>old.map(n=>n.id===id?{...n,...patch}:n));}
 function add(kind:GraphNode['kind']){
  const id=crypto.randomUUID();
  setNodes(old=>[...old,{id,kind,text:'',next:null,otherwise:null,x:16+(old.length%3)*220,y:20+Math.floor(old.length/3)*120}]);
  if(!entry)setEntry(id);
 }
 function remove(id:string){setNodes(old=>old.filter(n=>n.id!==id).map(n=>({...n,next:n.next===id?null:n.next,otherwise:n.otherwise===id?null:n.otherwise})));if(entry===id)setEntry('');}
 const label=(id:string)=>{const i=nodes.findIndex(n=>n.id===id);return i<0?'Missing':(i+1)+'. '+nodes[i].kind;};
 return <Card><h2>Visual workflow builder</h2><p className="muted">Create a bounded graph, drag nodes to arrange them, choose the entry and connect each output. Conditions test whether the current text contains a phrase (case-insensitive). A finish node returns the current output.</p>
 <div className="flex flex-wrap gap-2">{(['generate','contains','finish'] as const).map(k=><Button key={k} variant="outline" disabled={disabled||nodes.length>=12} onClick={()=>add(k)}>+ {k}</Button>)}</div>
 <div className="my-3 border border-border rounded-lg overflow-auto" style={{height:360}}>
 <div className="relative" style={{width:Math.max(680,...nodes.map(n=>n.x+200)),height:Math.max(340,...nodes.map(n=>n.y+100))}}>
 <svg className="absolute inset-0 pointer-events-none" width="100%" height="100%" aria-hidden="true">{nodes.flatMap(n=>[n.next,n.otherwise].map((t,i)=>{const target=nodes.find(x=>x.id===t);return target?<g key={n.id+':'+i}><line x1={n.x+90} y1={n.y+46} x2={target.x+90} y2={target.y+8} stroke={i===0?'#86c69f':'#d0ab70'} strokeWidth={2}/><text x={(n.x+target.x)/2+90} y={(n.y+target.y)/2+24} fill="currentColor" fontSize={10}>{n.kind==='contains'?(i===0?'Yes':'No'):'Next'}</text></g>:null;}))}</svg>
 {nodes.map((n,i)=><motion.div key={n.id} drag={!disabled} dragMomentum={false} dragElastic={0} onDragEnd={(_,info)=>update(n.id,{x:Math.max(0,Math.min(4000,Math.round(n.x+info.offset.x))),y:Math.max(0,Math.min(4000,Math.round(n.y+info.offset.y)))})} style={{position:'absolute',left:0,top:0,x:n.x,y:n.y,width:180}} className="rounded-lg border border-border bg-card p-3 cursor-grab select-none"><strong>{i+1}. {n.kind}</strong><p className="muted">{entry===n.id?'Entry node':n.text.slice(0,32)||'No instruction'}</p></motion.div>)}
 </div></div>
 <form onSubmit={e=>{e.preventDefault();if(disabled)return;setSaving(true);setError('');const graph:WorkflowGraph={entry,nodes};void graphs.create(name,graph).then(async()=>{setName('');setNodes([]);setEntry('');await onSaved();}).catch(e=>setError(String(e))).finally(()=>setSaving(false));}}>
 <label htmlFor="graphName">Workflow name</label><Input id="graphName" required maxLength={120} value={name} disabled={disabled} onChange={e=>setName(e.target.value)}/>
 <label htmlFor="entryNode">Entry node</label><select id="entryNode" value={entry} required disabled={disabled} onChange={e=>setEntry(e.target.value)}><option value="">Choose entry</option>{nodes.map(n=><option key={n.id} value={n.id}>{label(n.id)}</option>)}</select>
 {nodes.map(n=><div key={n.id} className="border border-border rounded-md p-3 space-y-2"><h3>{label(n.id)}</h3>{n.kind!=='finish'&&<><label htmlFor={'text-'+n.id}>{n.kind==='contains'?'Phrase to test':'AI instructions'}</label><Textarea id={'text-'+n.id} value={n.text} disabled={disabled} required maxLength={n.kind==='contains'?300:1200} onChange={e=>update(n.id,{text:e.target.value})}/>{(n.kind==='contains'?['next','otherwise'] as const:['next'] as const).map(key=><div key={key}><label htmlFor={key+n.id}>{n.kind==='contains'?(key==='next'?'If yes':'If no'):'Next node'}</label><select id={key+n.id} required disabled={disabled} value={n[key]??''} onChange={e=>update(n.id,{[key]:e.target.value||null})}><option value="">Choose target</option>{nodes.filter(x=>x.id!==n.id).map(x=><option key={x.id} value={x.id}>{label(x.id)}</option>)}</select></div>)}</>}
 <Button type="button" variant="outline" disabled={disabled} onClick={()=>remove(n.id)}>Remove node</Button></div>)}
 {error&&<p role="alert">{error}</p>}<Button disabled={disabled||!name.trim()||nodes.length<2||!entry}>Save visual workflow</Button></form></Card>
}
export function GraphTraceView({id,disabled}:{id:number;disabled:boolean}){
 const [trace,setTrace]=useState<GraphTrace[]|null>(null),[error,setError]=useState('');
 return <div><Button variant="outline" size="sm" disabled={disabled} onClick={()=>{setError('');void graphs.trace(id).then(setTrace).catch(e=>setError(String(e)));}}>Inspect graph execution</Button>{error&&<p role="alert">{error}</p>}{trace?.length===0&&<p className="muted">No graph steps for this run.</p>}{trace?.map(t=><details key={t.ordinal}><summary>Step {t.ordinal} · {t.node_id}</summary><p className="whitespace-pre-wrap break-words">{t.output}</p></details>)}</div>
}
