import { memo, useEffect, useState } from "react";
import { motion, useReducedMotion } from "motion/react";
import { invoke } from "@tauri-apps/api/core";
import Markdown from "react-markdown";
import remarkGfm from "remark-gfm";

const components = {
  a: ({ children }: { children?: React.ReactNode }) => <span>{children}</span>,
  img: ({ alt }: { alt?: string }) => <span>{alt}</span>,
};

function Source({ label, document }: { label: string; document?: number }) {
  const [excerpt, setExcerpt] = useState("");
  if (!document) return <>{label}</>;
  const section = Number(label.match(/[(]section (\d+)[)]$/)?.[1]);
  return <details onToggle={event => {
    if (event.currentTarget.open && !excerpt) {
      invoke<string>("cited_section", { document, section })
        .then(setExcerpt).catch(error => setExcerpt(String(error)));
    }
  }}>
    <summary>{label}</summary>
    <blockquote>{excerpt || "Opening excerpt…"}</blockquote>
  </details>;
}

export const Reply = memo(function Reply({ text, document }: { text: string; document?: number }) {
  const separator = "\n\nRetrieved excerpts\n";
  const start = text.lastIndexOf(separator);
  const lines = start < 0 ? [] : text.slice(start + separator.length).trim().split("\n");
  const sources = lines.length && lines.every(line => /^\[\d+\] .+ \(section \d+\)$/.test(line))
    ? lines : [];
  return <div className="reply">
    <Markdown skipHtml remarkPlugins={[remarkGfm]} components={components}>
      {sources.length ? text.slice(0, start) : text}
    </Markdown>
    {sources.length > 0 && <section className="citations" aria-label="Retrieved excerpts">
      <p>Retrieved excerpts</p>
      <ol>{sources.map((source, index) => <li key={index}><Source document={document} label={source.replace(/^\[\d+\] /, "")} /></li>)}</ol>
    </section>}
  </div>;
});

export function StreamingReply({ text, status }: { text: string; status: string }) {
  const reduce = useReducedMotion();
  const [shown, setShown] = useState("");
  useEffect(() => {
    if (reduce || !text.startsWith(shown)) {
      setShown(text);
      return;
    }
    if (shown === text) return;
    const timer = setTimeout(() => {
      const waiting = text.length - shown.length;
      let end = shown.length + Math.min(waiting, Math.max(2, Math.ceil(waiting / 5)));
      if (text.charCodeAt(end - 1) >= 0xd800 && text.charCodeAt(end - 1) <= 0xdbff) end++;
      setShown(text.slice(0, end));
    }, 28);
    return () => clearTimeout(timer);
  }, [reduce, shown, text]);

  return <>
    {shown ? <Reply text={shown} /> : <p className="generation-status">{status}</p>}
    <motion.span className="writing-caret" aria-hidden="true"
      animate={reduce ? undefined : { opacity: [1, 0.35, 1] }}
      transition={reduce ? undefined : { duration: 1.25, repeat: Infinity }} />
  </>;
}
