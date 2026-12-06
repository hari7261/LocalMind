import {useEffect,useState} from 'react';
import {api,type Conversation,type Message,type SystemInfo} from './api';

export function App(){
  const [items,setItems]=useState<Conversation[]>([]);
  const [active,setActive]=useState<number|null>(null);
  const [messages,setMessages]=useState<Message[]>([]);
  const [info,setInfo]=useState<SystemInfo|null>(null);
  const [title,setTitle]=useState('');
  const [draft,setDraft]=useState('');
  const [error,setError]=useState('');
  const [busy,setBusy]=useState(true);
  const [page,setPage]=useState<'workspace'|'system'>('workspace');
  async function run(fn:()=>Promise<void>){setBusy(true);setError('');try{await fn();}catch(e){setError(String(e));}finally{setBusy(false);}}
  async function select(id:number){const rows=await api.messages(id);setMessages(rows);setActive(id);setPage('workspace');setDraft('');}
  useEffect(()=>{void run(async()=>{const [rows,system]=await Promise.all([api.list(),api.system()]);setItems(rows);setInfo(system);if(rows[0])await select(rows[0].id);});},[]);
  const selected=items.find(x=>x.id===active);
  return <div className="shell">
    <aside><div className="brand"><span className="mark">L</span><div>LocalMind<small>Private workspace</small></div></div>
      <button className="nav" onClick={()=>setPage('workspace')} aria-current={page==='workspace'?'page':undefined}>Workspace</button>
      <button className="nav" onClick={()=>setPage('system')} aria-current={page==='system'?'page':undefined}>System</button>
      <form onSubmit={e=>{e.preventDefault();if(busy||!title.trim())return;void run(async()=>{const id=await api.create(title);setItems(await api.list());setTitle('');await select(id);});}}>
        <label htmlFor="title">New conversation</label><input id="title" placeholder="Conversation title" maxLength={120} required value={title} onChange={e=>setTitle(e.target.value)}/><button className="primary" disabled={busy||!title.trim()}>Create conversation</button>
      </form>
      <div className="history"><h2>Conversations</h2>{items.length===0&&<p className="muted">No conversations yet.</p>}{items.map(x=><button className={'nav '+(active===x.id?'selected':'')} key={x.id} disabled={busy} onClick={()=>void run(()=>select(x.id))}>{x.title}</button>)}</div>
      <div className="foot">Local storage · v{info?.version??'—'}</div>
    </aside>
    <main><header><div><div className="eyebrow">LOCAL DESKTOP</div><h1>{page==='system'?'System information':selected?.title??'Your workspace'}</h1></div><span className="status">Inference not installed</span></header>
      {error&&<div role="alert" className="error">{error}<button onClick={()=>setError('')}>Dismiss</button></div>}
      {busy&&<div role="status" className="muted">Working with local data…</div>}
      {page==='system'?<section className="panel"><h2>Device diagnostics</h2>{info?<dl><dt>Operating system</dt><dd>{info.os}</dd><dt>Architecture</dt><dd>{info.architecture}</dd><dt>Available logical threads</dt><dd>{info.available_threads??'Unavailable'}</dd><dt>Application version</dt><dd>{info.version}</dd></dl>:<p>Diagnostics unavailable.</p>}<p className="muted">RAM, CPU instruction checks and model compatibility are not implemented yet.</p></section>:<>
      <div className="notice">Foundation build: prompts are saved locally. AI generation will be available after the inference runtime is implemented. No simulated AI responses.</div>
      {selected?<><div className="actions"><button disabled={busy} onClick={()=>{const next=window.prompt('Rename conversation',selected.title);if(next!==null&&next.trim())void run(async()=>{await api.rename(selected.id,next);setItems(await api.list());});}}>Rename</button><button className="danger" disabled={busy} onClick={()=>{if(window.confirm('Permanently delete this conversation and its messages?'))void run(async()=>{await api.remove(selected.id);setActive(null);setMessages([]);setDraft('');setItems(await api.list());});}}>Delete</button></div>
      <section className="messages" aria-label="Saved messages">{messages.length===0?<p className="muted">Save your first prompt below.</p>:messages.map(m=><article key={m.id}><div className="eyebrow">{m.role==='user'?'YOU':'ASSISTANT'}</div><p>{m.content}</p><time>{new Date(m.created_at).toLocaleString()}</time></article>)}</section>
      <form className="composer" onSubmit={e=>{e.preventDefault();if(busy||!draft.trim())return;void run(async()=>{await api.append(selected.id,draft);setDraft('');setMessages(await api.messages(selected.id));setItems(await api.list());});}}><label htmlFor="draft">Save a prompt</label><textarea id="draft" value={draft} maxLength={16000} onChange={e=>setDraft(e.target.value)} placeholder="Write a prompt to save locally…" required/><button className="primary" disabled={busy||!draft.trim()}>Save prompt</button></form></>:<section className="empty"><h2>Start with a conversation</h2><p>Create one using the sidebar. Everything you save is stored in the local SQLite database.</p></section>}
      </>}
    </main>
  </div>;
}
