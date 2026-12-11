import './style.css';
import { AGENTS, OFFICE, agentById } from '../shared/roster.js';
import { createStage } from './stage.js';
import { createTags } from './tags.js';
import { createPanel } from './panel.js';
import { fetchConfig, getCode, setCode, getHistory } from './chat.js';
const $=id=>document.getElementById(id);
$('office-name').textContent=OFFICE.name;
$('office-subtitle').textContent=OFFICE.subtitle;
document.title=OFFICE.name+' · Sales & Marketing';
let selectedId=null, stage=null, tags=null;
const timers=new Map();
try { stage=createStage($('scene')); tags=createTags(stage,$('tags')); }
catch { $('scene').hidden=true; $('hint').textContent='Tampilan 3D tidak tersedia. Gunakan tombol nama agen untuk membuka chat.'; }
function setInset(){if(!stage)return;const el=$('panel');stage.setInset(selectedId && innerWidth>760 ? el.offsetWidth+24:0,selectedId && innerWidth<=760 ? el.offsetHeight:0);}
function setStatus(id,status){const c=stage?.office.byId.get(id);if(!c)return;clearTimeout(timers.get(id));c.status=status;if(status==='done')timers.set(id,setTimeout(()=>{if(c.status==='done')c.status='idle';},5000));}
const panel=createPanel({onSelect:selectAgent,onClose:closeChat,onStatus:setStatus,onNeedCode:()=>showGate('Kode akses salah atau belum diisi.'),isDemo:()=>false});
for(const a of AGENTS){const b=document.createElement('button');b.type='button';b.className='chip';b.textContent=a.name;b.dataset.id=a.id;b.addEventListener('click',()=>selectAgent(a.id));$('chips').append(b);}
const home=document.createElement('button');home.type='button';home.className='chip';home.textContent='Kantor';home.addEventListener('click',closeChat);$('chips').prepend(home);
function mark(){for(const b of $('chips').children)b.setAttribute('aria-pressed',String(b.dataset.id===selectedId || (!selectedId&&!b.dataset.id)));}
function selectAgent(id){const a=agentById(id);if(!a)return;if(selectedId&&stage)stage.office.byId.get(selectedId).selected=false;selectedId=id;document.body.classList.add('chatting');$('welcome').inert=true;$('panel').inert=false;$('panel').setAttribute('aria-hidden','false');panel.open(id);const c=stage?.office.byId.get(id);if(c){c.selected=true;c.wave();stage.focus('agent',c.worldHome.x,c.worldHome.z+0.9);stage.setRing(c,'#52796f');tags.setSelected(id);}requestAnimationFrame(setInset);mark();history.replaceState(null,'','#'+id);}
function closeChat(){if(selectedId&&stage)stage.office.byId.get(selectedId).selected=false;selectedId=null;panel.close();document.body.classList.remove('chatting');$('welcome').inert=false;$('panel').inert=true;$('panel').setAttribute('aria-hidden','true');stage?.setRing(null);tags?.setSelected(null);stage?.setInset(0,0);stage?.focus('overview');mark();history.replaceState(null,'',location.pathname+location.search);$('start-chat').focus({preventScroll:true});}
$('start-chat').addEventListener('click',()=>selectAgent('coordinator'));
stage?.onClick(id=>{if(id)selectAgent(id);});stage?.onHover(id=>tags?.setHovered(id));
addEventListener('resize',()=>requestAnimationFrame(()=>{setInset();if(!selectedId)stage?.focus('overview');}));addEventListener('keydown',e=>{if(e.key==='Escape'&&selectedId)closeChat();});
function showGate(message=''){$('gate').hidden=false;$('gate-error').hidden=!message;$('gate-error').textContent=message;setTimeout(()=>$('gate-input').focus(),50);}
$('gate-form').addEventListener('submit',async e=>{e.preventDefault();const code=$('gate-input').value.trim();if(!code)return;try{const r=await fetch('/api/verify',{headers:{'x-access-code':code}});if(!r.ok)return showGate('Kode akses salah atau server belum siap.');setCode(code);$('gate').hidden=true;$('gate-input').value='';}catch{showGate('Backend tidak dapat dihubungi.');}});
$('btn-export').addEventListener('click',()=>{if(!selectedId)return;const text=getHistory(selectedId).map(m=>`## ${m.role==='user'?'Anda':agentById(selectedId).name}\n\n${m.content}`).join('\n\n');const url=URL.createObjectURL(new Blob([text],{type:'text/markdown;charset=utf-8'}));const a=document.createElement('a');a.href=url;a.download=`chat-${selectedId}.md`;a.click();setTimeout(()=>URL.revokeObjectURL(url),1000);});
(async()=>{const cfg=await fetchConfig();$('connection').textContent=cfg.offline?'Backend offline':cfg.configured?'GPT-6 Luna':'GPT-6 Luna belum dikonfigurasi';if(cfg.offline){$('banner').hidden=false;$('banner').textContent='Backend belum terhubung. Jalankan npm run dev atau npm start.';}if(cfg.needsCode){let valid=false;if(getCode()){try{valid=(await fetch('/api/verify',{headers:{'x-access-code':getCode()}})).ok;}catch{}}if(!valid)showGate();}let id='';try{id=decodeURIComponent(location.hash.slice(1));}catch{}if(agentById(id))selectAgent(id);else mark();$('loading').classList.add('gone');setTimeout(()=>$('loading').remove(),900);})();
