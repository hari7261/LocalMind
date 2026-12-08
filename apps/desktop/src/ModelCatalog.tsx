import {invoke} from '@tauri-apps/api/core';
import {useEffect, useState} from 'react';
import {Button} from '@/components/ui/button';
import {Card} from '@/components/ui/card';

type Pack = {id:string; name:string; bytes:number; reason:string|null};

export function ModelCatalog({busy, install}: {busy:boolean; install:(id:string)=>void}) {
  const [packs, setPacks] = useState<Pack[]>([]);
  const [error,setError] = useState('');
  useEffect(() => { void invoke<Pack[]>('model_catalog').then(setPacks).catch(e=>setError(String(e))); }, [busy]);
  return <Card><h2>Optional offline models</h2><p role="status">{error}</p>
    {packs.map(p=><div key={p.id}><strong>{p.name}</strong> · {Math.ceil(p.bytes/1e6)} MB
      {p.reason ? <p>{p.reason}</p> : <Button disabled={busy} onClick={()=>install(p.id)}>Download and test</Button>}
    </div>)}</Card>;
}
