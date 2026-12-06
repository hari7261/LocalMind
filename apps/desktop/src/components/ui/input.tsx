import * as React from 'react';import {cn} from '@/lib/utils';
export function Input({className,...props}:React.ComponentProps<'input'>){return <input data-slot="input" className={cn('h-10 w-full rounded-md border border-border bg-background px-3 text-sm focus-visible:outline-2',className)} {...props}/>;}
