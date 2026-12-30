import {parseFragment, type DefaultTreeAdapterMap} from 'parse5'
import katex from 'katex'
import {h, type VNodeChild} from 'vue'

const allowed=new Set('p br hr div span small strong em b i u s sub sup section article blockquote mark h1 h2 h3 h4 pre code ul ol li dl dt dd table thead tbody tfoot th tr td figure figcaption ruby rt rp'.split(' '))
const blocked=new Set('script style iframe template svg math object embed video audio canvas form button input textarea select link meta noscript details'.split(' '))
const formula=/(\\\([\s\S]*?\\\)|\\\[[\s\S]*?\\\]|\$\$[\s\S]*?\$\$|\$[^$\n]+\$)/g
function math(text:string):VNodeChild[] {
 return text.split(formula).map((s,i)=>{
 if(!(i%2)||s.length>4096)return s
 const n=s.startsWith('$')&&!s.startsWith('$$')?1:2
 try{
 const markup=katex.renderToString(s.slice(n,-n),{trust:false,maxExpand:300,maxSize:12,throwOnError:true,strict:'ignore',output:'html',displayMode:s.startsWith('\\[')||s.startsWith('$$')})
 // KaTeX output only. No package markup or user CSS crosses this boundary.
 return h('span',{innerHTML:markup})
 }catch{return h('code',{title:'不支持此公式，显示原文'},s)}
 })
}

export function renderFace(source:string,images:Record<string,string>,pick?:{value:string}){
 let count=0
 function walk(node:DefaultTreeAdapterMap['childNode'],depth:number,pre=false):VNodeChild{
 if(++count>30000||depth>64)throw Error('内容层级或长度超限')
 if('value' in node)return pre?node.value:math(node.value)
 if(!('tagName' in node))return null
 const tag=node.tagName
 const attr=(name:string)=>node.attrs.find(a=>a.name===name)?.value
 if(blocked.has(tag)||attr('hidden')!==undefined||attr('aria-hidden')==='true'||/display\s*:\s*none|visibility\s*:\s*hidden/i.test(attr('style')||''))return null
 if(tag==='img'){
 const name=attr('src')||''
 const data=Object.hasOwn(images,name)?images[name]:''
 return /^data:image\/(png|jpeg|svg\+xml);base64,/.test(data)?h('img',{src:data,alt:'题图',onError:(ev:Event)=>{(ev.target as HTMLImageElement).alt='题图加载失败，请核对原卡'}}):h('small','[图片不可用]')
 }
 const kids=node.childNodes.map(n=>walk(n,depth+1,pre||tag==='code'||tag==='pre'))
 const cls=(attr('class')||'').split(/\s+/)
 if(cls.includes('choice')&&pick){
 const key=String(count)
 return h('button',{class:['option',{picked:pick.value===key}],'aria-pressed':pick.value===key,onClick:()=>pick.value=pick.value===key?'':key},kids)
 }
 const attrs:Record<string,string|number>={}
 if(tag==='td'||tag==='th')for(const k of ['colspan','rowspan'])attrs[k]=Math.min(64,Math.max(1,Number(attr(k))||1))
 return h(allowed.has(tag)?tag:'span',attrs,kids)
 }
 try{
 const nodes=parseFragment(source).childNodes.map(n=>walk(n,0))
 return nodes.some(Boolean)?nodes:h('small','此卡面无法安全显示，请检查原始字段')
 }catch{return h('small','卡面过于复杂，请检查原始字段')}
}
