export const isLocal=(m='')=>m.startsWith('local:') && m.length > 6 && !/[:-]cloud$/i.test(m);
export const localBase=()=> (process.env.LOCAL_LLM_URL || 'http://127.0.0.1:11434').replace(/\/v1\/?$/, '').replace(/\/$/,'');
let tail=Promise.resolve();
export async function streamLocal(args){
 const previous=tail;let release;tail=new Promise(r=>release=r);await previous;
 try{return await run(args);}finally{release();}
}
async function run({model,system,messages,maxTokens=1500,signal,onText,format}){
 const base=localBase();const url=new URL(base);
 if(!['127.0.0.1','localhost','[::1]'].includes(url.hostname))throw Object.assign(new Error('Endpoint harus Ollama pada laptop ini.'),{local:true});
 signal?.throwIfAborted();
 let res;try{res=await fetch(base+'/api/chat',{method:'POST',headers:{'Content-Type':'application/json'},body:JSON.stringify({model:model.slice(6),messages:[{role:'system',content:system},...messages],stream:true, ...(format ? {format} : {}),think:process.env.OLLAMA_THINK==='true',keep_alive:'5m',options:{num_predict:maxTokens,num_ctx:Number(process.env.OLLAMA_CONTEXT||8192),temperature:format ? 0 : 0.5}}),redirect:'error',signal:AbortSignal.any([signal||new AbortController().signal,AbortSignal.timeout(300000)])});}catch(e){if(signal?.aborted)throw signal.reason;throw Object.assign(new Error('Ollama tidak dapat dihubungi atau melewati batas 5 menit.'),{local:true});}
 if(!res.ok)throw Object.assign(new Error('Ollama HTTP '+res.status+': '+(await res.text()).slice(0,200)),{local:true});
 const reader=res.body.getReader();const decoder=new TextDecoder();let buf='',done=false;const usage={input:0,output:0};
 function parse(line){if(!line.trim())return;const j=JSON.parse(line);if(j.error)throw Object.assign(new Error(j.error),{local:true});if(j.message?.content)onText(j.message.content);if(j.done){done=true;usage.input=j.prompt_eval_count||0;usage.output=j.eval_count||0;}}
 for(;;){const r=await reader.read();if(r.done)break;buf+=decoder.decode(r.value,{stream:true});let i;while((i=buf.indexOf('\n'))>=0){parse(buf.slice(0,i));buf=buf.slice(i+1);}}
 buf+=decoder.decode();parse(buf);if(!done)throw Object.assign(new Error('Respons Ollama terputus. Silakan ulangi.'),{local:true});return usage;
}
