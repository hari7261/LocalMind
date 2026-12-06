import { invoke } from "@tauri-apps/api/core";
import { FormEvent, useEffect, useRef, useState } from "react";
import { createRoot } from "react-dom/client";
import "./styles.css";

type Chat = { id: number; title: string };
type Message = { role: string; body: string };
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
  const [limit, setLimit] = useState(() => Number(localStorage.getItem("limit")) || 160);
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
        if (active) timer = setTimeout(poll, 300);
      }
    }
    timer = setTimeout(poll, 200);
    return () => { active = false; clearTimeout(timer); };
  }, [running]);

  useEffect(() => {
    if (page === "Chat") bottom.current?.scrollIntoView({ block: "end" });
  }, [page, messages, pending, partial]);

  async function openChat(id: number) {
    try {
      const history = await invoke<Message[]>("history", { id });
      setMessages(history);
      setChat(id);
      setDocument(null);
      setPage("Chat");
    } catch (reason) {
      report(reason);
    }
  }

  function newChat(source: DocumentItem | null = null) {
    setChat(null);
    setDocument(source);
    setMessages([]);
    setQuestion("");
    setPage("Chat");
  }

  async function send(summary = false) {
    const input = summary ? "Summarize the document excerpts in a few bullet points." : question.trim();
    if (!input || running) return;
    setRunning(true);
    setError("");
    setNotice("");
    setPending(input);
    setPartial("");
    setStage("starting");
    setQuestion("");
    try {
      const result = await invoke<{ id: number; stopped: boolean }>("ask", {
        id: chat, question: input, document: document?.id ?? null, summarize: summary, threads, limit,
      });
      setChat(result.id);
      setMessages(await invoke<Message[]>("history", { id: result.id }));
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
      const id = await invoke<number | null>("import_document");
      if (id !== null) {
        await refresh();
        setNotice("Document indexed.");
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
  return (
    <div className="shell">
      <header>
        <div><h1>LocalMind</h1><span className="status"><i /> On-device</span></div>
        {page === "Chat" && <button disabled={running} onClick={() => newChat()}>New chat</button>}
      </header>
      <main>
        {error && <div className="error" role="alert">{error}<button onClick={() => setError("")}>Dismiss</button></div>}
        {notice && <p role="status" className="notice">{notice}</p>}
        {page === "Chat" && <>
          {document && <div className="source"><span>Using {document.name}</span>
            <button disabled={running} onClick={() => void send(true)}>Summary</button>
            <button disabled={running} onClick={() => setDocument(null)}>Clear</button></div>}
          {messages.length === 0 && !pending && <section className="welcome">
            <h2>What’s on your mind?</h2>
            <p>Ask a question or start a chat with a document from your library.</p>
            <button onClick={() => setPage("Library")}>Open library</button>
          </section>}
          <div className="messages">
            {messages.map((item, i) => <article className={item.role} key={i}>
              <strong>{item.role === "user" ? "You" : "LocalMind"}</strong><p>{item.body}</p>
            </article>)}
            {pending && <article className="user"><strong>You</strong><p>{pending}</p></article>}
            {running && <article className="assistant" aria-busy="true"><strong>LocalMind</strong>
              <p>{partial || (stage === "preparing" ? "Preparing the bundled model…" : "Generating on this device…")}</p>
            </article>}
            <div ref={bottom} />
          </div>
        </>}
        {page === "Library" && <section>
          <h2>Document library</h2>
          <p>Import TXT, Markdown, CSV, text-based PDF, DOCX, or XLSX files up to 5 MB.</p>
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
          <article><strong>Model</strong><p>Qwen3 0.6B · Q4_K_M · CPU inference</p></article>
          <label className="setting">CPU threads <select aria-label="CPU threads" value={threads} disabled={running}
            onChange={e => { const value = Number(e.target.value); setThreads(value); localStorage.setItem("threads", String(value)); }}>
            {[1, 2, 3, 4].map(value => <option key={value}>{value}</option>)}
          </select></label>
          <label className="setting">Response token limit <select aria-label="Response token limit" value={limit} disabled={running}
            onChange={e => { const value = Number(e.target.value); setLimit(value); localStorage.setItem("limit", String(value)); }}>
            {[64, 160, 256, 384].map(value => <option key={value}>{value}</option>)}
          </select></label>
        </section>}
      </main>
      {page === "Chat" && <form className="composer row" onSubmit={(event) => { event.preventDefault(); void send(); }}>
        <textarea aria-label="Message" placeholder="Message LocalMind" rows={1} value={question} maxLength={600}
          onChange={event => setQuestion(event.target.value)} />
        {running ? <button type="button" onClick={() => void stop()} disabled={stopping}>{stopping ? "Stopping…" : "Stop"}</button>
          : <button className="primary" disabled={!question.trim()}>Send</button>}
      </form>}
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
