import {test} from 'node:test'
import assert from 'node:assert/strict'
import {createSSRApp,h} from 'vue'
import {renderToString} from 'vue/server-renderer'
import {renderFace} from '../src/memory/safe'
const html=(s:string)=>renderToString(createSSRApp({render:()=>h('div',[renderFace(s,{})])}))
test('inert fragments discard active markup, hidden answers and external sources',async()=>{
 const out=await html('<p onclick="steal()">题目</p><script>steal()</script><pre hidden>答案</pre><span style="display:none">答案</span><iframe src="//x"></iframe><svg onload="steal()"></svg><img src="https://example.invalid" onerror="steal()"><a href="file:///x">文字</a>')
 assert.match(out,/题目/); assert.doesNotMatch(out,/steal|onerror|onclick|iframe|script|svg|https:|file:|答案/)
})
test('local math and code, blocked KaTeX resource directives',async()=>{
 const out=await html(String.raw`\(x^2\)<pre><code>a &lt; b</code></pre>\(\includegraphics{https://example.invalid/x}\)`)
 assert.match(out,/katex/);assert.match(out,/a &lt; b/);assert.doesNotMatch(out,/<img|href=|src=/)
})
