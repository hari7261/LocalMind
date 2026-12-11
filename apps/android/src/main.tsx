import { ModelCatalog } from "./ModelCatalog";
import { invoke } from "@tauri-apps/api/core";
import { FormEvent, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import { ArrowDown, ArrowUp, BookOpen, FileText, History, MessageCircle, PenLine, Plus, Settings2, Sparkles, Square } from "lucide-react";
import { Reply, StreamingReply } from "./reply";
import "./styles.css";

type Chat = { id: number; title: string };
type Message = { document?: number; role: string; body: string };
type DocumentItem = { id: number; name: string };
type Passage = { name: string; section: number; text: string };
type Page = "Chat" | "Library" | "History" | "Settings";

function App() {
  const [page, setPage] = useState<Page>("Chat");
  const [chats, setChats] = useState<Chat[]>([]);
  const [docs, setDocs] = useState<DocumentItem[]>([]);
  const [messages, setMessages] = useState<Message[]>([]);
  const [chat, setChat] = useState<number | null>(null);
  const [document, setDocument] = useState<DocumentItem | null>(null);
  const [preview, setPreview] = useState<Passage[]>([]);
  const [term, setTerm] = useState("");
  const [searchResults, setSearchResults] = useState<Passage[] | null>(null);
  const [question, setQuestion] = useState("");
  const [pending, setPending] = useState("");
  const [partial, setPartial] = useState("");
  const [stage, setStage] = useState("");
  const [running, setRunning] = useState(false);
  const [stopping, setStopping] = useState(false);
  const [importing, setImporting] = useState(false);
  const [error, setError] = useState("");
  const [notice, setNotice] = useState("");
  const [threads, setThreads] = useState(() => Number(localStorage.getItem("threads")) || 2);
  const [limit, setLimit] = useState(() => Number(localStorage.getItem("limit")) || 768);
  const [nearBottom, setNearBottom] = useState(true);
  const follow = useRef(true);
  const composer = useRef<HTMLTextAreaElement>(null);
  const bottom = useRef<HTMLDivElement>(null);

  async function refresh() {
    const [nextChats, nextDocs] = await Promise.all([
      invoke<Chat[]>("chats"), invoke<DocumentItem[]>("library"),
    ]);
    setChats(nextChats);
    setDocs(nextDocs);
    return nextChats;
  }

  function report(reason: unknown) {
    setError(String(reason));
  }

  useEffect(() => {
    void refresh().catch(report);
  }, []);

  useEffect(() => {
    if (!running) return;
    let active = true;
    let timer: ReturnType<typeof setTimeout>;
    async function poll() {
      try {
        const state = await invoke<{ text: string; stage: string }>("progress");
        if (active && state.stage !== "idle") {
          setPartial(state.text);
          setStage(state.stage);
        }
      } catch (reason) {
        if (active) report(reason);
      } finally {
        if (active) timer = setTimeout(poll, 90);
      }
    }
    timer = setTimeout(poll, 90);
    return () => { active = false; clearTimeout(timer); };
  }, [running]);

  useEffect(() => {
    if (page === "Chat" && follow.current) bottom.current?.scrollIntoView({ block: "end" });
  }, [page, messages, pending, partial]);

  useEffect(() => {
    const input = composer.current;
    if (!input) return;
    input.style.height = "auto";
    input.style.height = `${Math.min(input.scrollHeight, 130)}px`;
  }, [question, page]);

  function jumpToLatest() {
    follow.current = true;
    setNearBottom(true);
    bottom.current?.scrollIntoView({ block: "end" });
  }

  async function openChat(id: number) {
    try {
      const history = await invoke<Message[]>("history", { id });
      follow.current = true;
      setMessages(history);
      setChat(id);
      const state = await invoke<{document:number|null;draft:string|null}>("conversation_state",{id});
      setDocument(docs.find(item=>item.id===state.document) ?? null);
      setPage("Chat");
      if (state.draft !== null) {
        setRunning(true); setPartial(state.draft); setStage("generating");
        try {
          await invoke("ask",{id,question:"Resume saved draft",document:state.document,summarize:false,continueDraft:true,threads,limit});
          setMessages(await invoke<Message[]>("history",{id}));
        } finally {setRunning(false);setStopping(false);setPartial("");}
      }
    } catch (reason) {
      report(reason);
    }
  }

  function newChat(source: DocumentItem | null = null) {
    follow.current = true;
    setChat(null);
    setDocument(source);
    setMessages([]);
    setQuestion("");
    setPage("Chat");
  }

  async function send(mode: "message" | "summary" = "message") {
    const input = mode === "summary" ? "Summarize the entire document in a few bullet points."
      : question.trim();
    if (!input || running) return;
    follow.current = true;
    setNearBottom(true);
    setRunning(true);
    setError("");
    setNotice("");
    setPending(input);
    setPartial("");
    setStage("starting");
    setQuestion("");
    try {
      const result = await invoke<{ id: number; stopped: boolean; hit_limit: boolean }>("ask", {
        id: chat, question: input, document: document?.id ?? null, summarize: mode === "summary", threads, limit,
      });
      setChat(result.id);
      setMessages(await invoke<Message[]>("history", { id: result.id }));
      if (result.hit_limit) setNotice("Draft saved incomplete. The model reached its safe generation boundary.");
      if (result.stopped) setNotice("Generation stopped.");
      await refresh();
    } catch (reason) {
      report(reason);
      setQuestion(input);
      try {
        await refresh();
        if (chat !== null) setMessages(await invoke<Message[]>("history", { id: chat }));
      } catch (refreshError) {
        report(refreshError);
      }
    } finally {
      setPending("");
      setPartial("");
      setRunning(false);
      setStopping(false);
    }
  }

  async function stop() {
    setStopping(true);
    try {
      await invoke("stop");
    } catch (reason) {
      setStopping(false);
      report(reason);
    }
  }

  async function importFile() {
    if (importing) return;
    setError("");
    setNotice("");
    setImporting(true);
    try {
      const result = await invoke<{id:number;unreadable:number[]} | null>("import_document");
      if (result !== null) {
        await refresh();
        setNotice(result.unreadable.length ? "Indexed readable text. Unreadable pages: " + result.unreadable.join(", ") : "Document indexed.");
      }
    } catch (reason) {
      report(reason);
    } finally {
      setImporting(false);
    }
  }

  async function find(event: FormEvent) {
    event.preventDefault();
    setError("");
    setPreview([]);
    try {
      setSearchResults(await invoke<Passage[]>("search", { query: term.trim() }));
    } catch (reason) {
      report(reason);
    }
  }

  async function showPreview(id: number) {
    setError("");
    try {
      setPreview(await invoke<Passage[]>("preview", { id }));
      setSearchResults(null);
    } catch (reason) {
      report(reason);
    }
  }

  async function remove(kind: "chat" | "document", id: number, name: string) {
    if (!window.confirm(`Delete “${name}” from this device?`)) return;
    try {
      await invoke(`remove_${kind}`, { id });
      if (kind === "chat" && chat === id) {
        setChat(null);
        setMessages([]);
      }
      if (kind === "document" && document?.id === id) setDocument(null);
      setPreview([]);
      setSearchResults(null);
      await refresh();
    } catch (reason) {
      report(reason);
    }
  }

  const excerpts = searchResults ?? preview;
  const pages = { Chat: MessageCircle, Library: BookOpen, History, Settings: Settings2 };
  return (
    <div className="shell">
      <header>
        <div className="brand"><span className="brand-mark"><Sparkles size={20} /></span><div><h1>LocalMind</h1><span className="status"><i /> On-device</span></div></div>
        {page === "Chat" && <button disabled={running} onClick={() => newChat()}><Plus size={17} /> New chat</button>}
      </header>
      <main onScroll={event => {
        const pane = event.currentTarget;
        const near = pane.scrollHeight - pane.scrollTop - pane.clientHeight < 96;
        follow.current = near;
        setNearBottom(near);
      }}>
        {error && <div className="error" role="alert">{error}<button onClick={() => setError("")}>Dismiss</button></div>}
        {notice && <p role="status" className="notice">{notice}</p>}
        {page === "Chat" && <>
          {document && <div className="source"><span>Using {document.name}</span>
            <button disabled={running} onClick={() => void send("summary")}>Summary</button>
            <button disabled={running} onClick={() => setDocument(null)}>Clear</button></div>}
          {messages.length === 0 && !pending && <section className="welcome">
            <span className="welcome-mark"><Sparkles size={27} /></span>
            <h2>What would you like to work on?</h2>
            <div className="suggestions">
              <button onClick={() => { setQuestion("Help me outline a book and draft the first section. My idea is "); composer.current?.focus(); }}><PenLine size={18} /> Start a draft</button>
              <button onClick={() => setPage("Library")}><FileText size={18} /> Open library</button>
            </div>
          </section>}
          <div className="messages">
            {messages.map((item, i) => <article className={item.role} key={i}>
              <strong>{item.role === "user" ? "You" : "LocalMind"}</strong>{item.role === "assistant" ? <Reply text={item.body} document={item.document} /> : <p>{item.body}</p>}
            </article>)}
            {pending && <article className="user"><strong>You</strong><p>{pending}</p></article>}
            {running && <article className="assistant" aria-busy="true"><strong>LocalMind</strong>
              <StreamingReply text={partial} status={stage === "preparing" ? "Preparing the bundled model…" : stage.startsWith("Reading") ? stage : "Generating on this device…"} />
            </article>}
            <div ref={bottom} />
          </div>
        </>}
        {page === "Library" && <section>
          <h2>Document library</h2>
          <p>Import TXT, Markdown, CSV, PDF with offline Latin-script OCR, DOCX, or XLSX files up to 32 MB.</p>
          <button disabled={importing} onClick={() => void importFile()}>
            {importing ? "Importing…" : "Import document"}
          </button>
          <form className="row search" onSubmit={(event) => void find(event)}>
            <input aria-label="Search indexed documents" value={term} onChange={event => setTerm(event.target.value)} maxLength={150} placeholder="Search documents" />
            <button disabled={!term.trim()}>Search</button>
          </form>
          {searchResults && searchResults.length === 0 && <p>No matching excerpts.</p>}
          {excerpts.map((item, i) => <article key={i}>
            <strong>{item.name} · Section {item.section}</strong><p>{item.text}</p>
          </article>)}
          {docs.map(file => <article key={file.id}>
            <strong>{file.name}</strong>
            <div className="row actions">
              <button disabled={running} onClick={() => newChat(file)}>Ask document</button>
              <button onClick={() => void showPreview(file.id)}>Preview</button>
              <button onClick={() => void remove("document", file.id, file.name)}>Delete document</button>
            </div>
          </article>)}
        </section>}
        {page === "History" && <section>
          <h2>Chat history</h2>
          {chats.length === 0 && <p>Conversations you start will appear here.</p>}
          {chats.map(item => <article key={item.id}>
            <strong>{item.title}</strong>
            <div className="row actions">
              <button disabled={running} onClick={() => void openChat(item.id)}>Open chat</button>
              <button onClick={() => void invoke("share_chat", { id: item.id }).catch(report)}>Share chat</button>
              <button disabled={running} onClick={() => void remove("chat", item.id, item.title)}>Delete chat</button>
            </div>
          </article>)}
        </section>}
        {page === "Settings" && <section>
          <h2>Settings</h2>
          <ModelCatalog disabled={running} />
          <label className="setting">CPU threads <select aria-label="CPU threads" value={threads} disabled={running}
            onChange={e => { const value = Number(e.target.value); setThreads(value); localStorage.setItem("threads", String(value)); }}>
            {[1, 2, 3, 4].map(value => <option key={value}>{value}</option>)}
          </select></label>
          <label className="setting">Generation chunk size <select aria-label="Generation chunk size" value={limit} disabled={running}
            onChange={e => { const value = Number(e.target.value); setLimit(value); localStorage.setItem("limit", String(value)); }}>
            {[64, 160, 256, 384, 768, 1024, 1536].map(value => <option key={value}>{value}</option>)}
          </select></label>
        </section>}
      </main>
      {page === "Chat" && <div className="composer-area">
        {!nearBottom && <button className="jump" aria-label="Jump to latest" onClick={jumpToLatest}><ArrowDown size={18} /></button>}
        <form className="composer row" onSubmit={(event) => { event.preventDefault(); void send(); }}>
        <textarea ref={composer} aria-label="Message" placeholder="Message LocalMind" rows={1} value={question} maxLength={1200}
          onChange={event => setQuestion(event.target.value)} />
        {running ? <button type="button" className="composer-action" aria-label={stopping ? "Stopping" : "Stop"} onClick={() => void stop()} disabled={stopping}><Square size={16} /></button>
          : <button className="primary composer-action" aria-label="Send" disabled={!question.trim()}><ArrowUp size={21} /></button>}
        </form></div>}
      <nav aria-label="Workspace">
        {(["Chat", "Library", "History", "Settings"] as const).map(item =>
          <button key={item} aria-current={item === page ? "page" : undefined} onClick={() => {
            setPage(item); setNotice("");
          }}>{item}</button>)}
      </nav>
    </div>
  );
}

createRoot(document.getElementById("root")!).render(<App />);
