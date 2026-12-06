import * as React from 'react';import {cn} from '@/lib/utils';
export function Card({className,...props}:React.ComponentProps<'section'>){return <section data-slot="card" className={cn('rounded-xl border border-border bg-card p-5 shadow-sm',className)} {...props}/>;}
