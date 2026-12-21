"use strict";
(async()=>{
const $=id=>document.getElementById(id), pretty=x=>JSON.stringify(x,null,2);
const encoder=new TextEncoder(),decoder=new TextDecoder();
const seed=JSON.parse($("seed-data").textContent),meta=JSON.parse($("build-data").textContent);
const CW=8,CH=16,spaces=["right","below","left","above"];
let engine,state,frame,canvas={cols:120,rows:36},fixedCols=null,selectedSubject=null;
let guide=0,layoutMode=false,moving=null,resizing=null,dragged=null,pointerDrag=null,leaderUntil=0,ready=false;
let scheduled=false,layoutSelection=null,pendingDestination=null;
const sidebarFolded=new Set();
const node=(tag,text,cls)=>{const n=document.createElement(tag);if(text!==undefined)n.textContent=text;if(cls)n.className=cls;return n;};
const key=x=>JSON.stringify(x,(_k,v)=>v&&typeof v==="object"&&!Array.isArray(v)?Object.fromEntries(Object.keys(v).sort().map(k=>[k,v[k]])):v);
const equal=(a,b)=>key(a)===key(b);
const has=(map,id)=>Object.prototype.hasOwnProperty.call(map,id);
function btn(text,fn,cls,focusKey){const n=node("button",text,cls);n.type="button";n.onclick=e=>{e.stopPropagation();fn(e);};if(focusKey)n.dataset.focusKey=focusKey;return n;}
function options(id,rows,preferred){const e=$(id),old=e.value;e.replaceChildren(...rows.map(([v,t])=>{const o=node("option",t);o.value=v;return o;}));e.value=rows.some(r=>r[0]===preferred)?preferred:rows.some(r=>r[0]===old)?old:rows[0]?.[0]??"";e.disabled=!rows.length;}
function title(subject){const maps={project:"projects",workspace:"workspaces",tab:"tabs",group:"groups",view:"views",tag:"tags"};const item=state[maps[subject.kind]]?.[subject.id];return item?.name??item?.title??subject.id;}
function subjects(){return ["project","workspace","group","tab","view","tag"].flatMap(kind=>Object.keys(state[{project:"projects",workspace:"workspaces",group:"groups",tab:"tabs",view:"views",tag:"tags"}[kind]]).map(id=>({kind,id})));}
function sourceFingerprint(s){return key([s.tabs,Object.fromEntries(Object.entries(s.workspaces).map(([id,w])=>[id,w.source]))]);}
function rpc(request){
 const bytes=encoder.encode(key(request));if(bytes.length>4*1024*1024)return {outcome:"refused",error:{code:"input_limit",message:"요청이 4 MiB를 넘습니다."}};
 engine.monolex_model_input_reset();for(const byte of bytes)engine.monolex_model_input_push(byte);
 const length=engine.monolex_model_execute();if(length>8*1024*1024)throw Error("응답 크기 제한 초과");
 const out=new Uint8Array(length);for(let i=0;i<length;i++)out[i]=engine.monolex_model_output_byte(i);
 return JSON.parse(decoder.decode(out));
}
function query(op,args={},snapshot=state){const r=rpc({action:"query",state:snapshot,query:{op,...args}});if(r.outcome!=="ok")throw Error(`${r.error.code}: ${r.error.message}`);return r.answer;}
function measure(){const available=Math.max(1,Math.floor($("stage-host").clientWidth/CW));return {cols:Math.min(240,fixedCols??available),rows:Math.min(80,Math.max(0,Number($("rows").value)||0))};}
function tell(message,refused=false){$("status").textContent=message;$("status").className=refused?"refused":"";}
function cancelTransient(){if($("preview-json"))$("preview-json").textContent="";moving=null;resizing=null;dragged=null;pointerDrag=null;document.querySelectorAll(".drop-mark").forEach(n=>n.remove());}
function commit(request,label,wire,guided=false){
 const before=state,beforeSource=sourceFingerprint(state);if(!guided)guide=-1;
 const result=rpc(request);cancelTransient();
 if(result.outcome==="ok"&&result.state)state=result.state;
 $("migration-json").textContent=result.migration?pretty(result.migration):"";
 $("command-json").textContent=typeof wire==="string"?wire:pretty(wire);
 renderAll();
 tell(result.outcome==="ok"?`${label} · revision ${before.revision} → ${state.revision}`:`${label} · ${result.error.code}: ${result.error.message}`,result.outcome!=="ok");
 $("invariants").replaceChildren(node("span",beforeSource===sourceFingerprint(state)?"작업 ID·출처·native 참조 유지":"등록 데이터 변경"),node("span",`등록 ${Object.keys(state.tabs).length} · 표시 ${Object.keys(frame.placements).length}`),node("span","native 실행/입력 0"));
 return result;
}
function dispatch(commands,label,guided=false){const list=Array.isArray(commands)?commands:[commands];return commit({action:"apply",state,commands:list},label,list,guided);}
function currentView(){return state.views[state.surface.active_view];}
function currentSurface(){return state.surface.views[state.surface.active_view]??{};}
function unique(prefix,map){let n=1;while(map[`${prefix}-${n}`])n++;return `${prefix}-${n}`;}
function checks(id){return Array.from($(id).querySelectorAll("input:checked"),n=>n.value);}
function tagChecks(id){const old=new Set(checks(id));$(id).replaceChildren(...Object.values(state.tags).map(t=>{const label=node("label");const box=node("input");box.type="checkbox";box.value=t.id;box.checked=old.has(t.id);label.append(box,document.createTextNode(` #${t.name}`));return label;}));}
function chooseSubject(subject){selectedSubject=subject;$("tag-subject").value=key(subject);renderTagEditor();renderFrame();}
function focusWork(tab){const view=currentView();if(!view)return;const ops=[];if(view.hidden.includes(tab))ops.push({op:"view.show",view:view.id,tab});ops.push({op:"view.focus",view:view.id,tab});dispatch(ops,`${tab} 선택`);$("canvas").focus({preventScroll:true});}
function startDrag(el,unit){el.draggable=true;el.addEventListener("dragstart",e=>{const item=typeof unit==="string"?{tab:unit}:unit;dragged={...item,view:state.surface.active_view};e.dataTransfer.setData("text/plain",item.tab??item.anchor);e.dataTransfer.effectAllowed="move";});el.addEventListener("dragend",()=>{dragged=null;clearGhost();});}
function locationLabel(subject){return `${subject.kind} · ${title(subject)} (${subject.id})`;}
function editDerived(rule){
 const found=currentView()?.policy.grouping.find(r=>r.id===rule);if(!found)return;
 $("group-form").closest("details").open=true;$("group-scope").value=key(found.scope);
 document.querySelectorAll("#group-tags input").forEach(n=>n.checked=found.tags.includes(n.value));
 $("apply-group").focus();tell(`계산된 묶음 · ${rule}의 기준을 편집합니다.`);
}
function relationCommand(source,destination){
 if(!source?.subject||source.derived||!["tab","group"].includes(source.subject.kind))return null;
 const member=source.subject;
 if(!source.edge_parent||(member.kind==="group"&&source.edge_parent.kind==="group"&&destination.kind==="workspace"))return {op:"relation.link",parent:destination,member};
 return {op:"relation.move",from:source.edge_parent,to:destination,member};
}
function relationApply(source,destination){
 const command=relationCommand(source,destination);if(!command)return;
 const result=dispatch(command,command.op==="relation.link"?"여기에 연결 · 현재 참조와 원본 유지":"이 참조 이동 · 원본 유지");
 if(result.outcome==="ok"){pendingDestination=destination;renderDestination();}
}
function renderTree(n){
 const li=node("li"),row=node("div",undefined,`tree-row ${n.subject.kind==="tab"?"work-row":"group-row"}`);
 const work=n.subject.kind==="tab",id=n.subject.id,view=currentView();
 const folded=sidebarFolded.has(n.anchor);
 if(n.children.length)row.append(btn(folded?"▸":"▾",()=>{folded?sidebarFolded.delete(n.anchor):sidebarFolded.add(n.anchor);renderSidebar();},"tree-fold",`tree-fold-${n.anchor}`));
 if(work&&view?.hidden.includes(id))row.classList.add("hidden-row");
 const choose=()=>n.derived?editDerived(n.role.rule):work?focusWork(id):chooseSubject(n.subject);
 const b=btn(n.title,choose,work&&currentSurface().focus===id?"active":"",`tree-${n.anchor}`);
 b.title=n.derived?`계산된 묶음 · 규칙 ${n.role.rule}`:locationLabel(n.subject);
 if(work){row.dataset.workRef=id;startDrag(b,{tab:id,subject:n.subject,edge_parent:n.edge_parent});}
 else{row.dataset.scopeRef=key(n.subject);row.dataset.anchor=n.anchor;if(!n.derived)startDrag(b,{anchor:n.anchor,subject:n.subject,edge_parent:n.edge_parent});}
 if(!n.derived&&["workspace","group"].includes(n.subject.kind)){
  row.addEventListener("dragover",e=>{if(!dragged)return;const c=relationCommand(dragged,n.subject);if(!c)return;e.preventDefault();e.stopPropagation();const p=preview([c]);clearGhost();tell(p?`${c.op==="relation.link"?"여기에 연결 · 현재 하위 참조 유지":"이 참조 이동"}: ${title(n.subject)}`:"이 관계를 적용할 수 없습니다.",!p);});
  row.addEventListener("drop",e=>{if(!dragged)return;e.preventDefault();e.stopPropagation();const held=dragged;relationApply(held,n.subject);});
 }
 row.append(b,node("span",id,"id"));
 if(work&&has(frame.placements,id))row.append(node("span","보임","badge"));
 li.append(row);if(n.tags.length)li.append(node("div",n.tags.map(t=>`#${state.tags[t]?.name??t}`).join(" "),"row-tags"));
 if(n.children.length&&!folded){const ul=node("ul",undefined,"tree");ul.append(...n.children.map(renderTree));li.append(ul);}return li;
}
function renderDestination(){const b=$("destination-view");b.hidden=!pendingDestination;b.textContent=pendingDestination?`${title(pendingDestination)}로 이동됨 · 목적지 보기`:"";}
function renderRelations(){
 const rows=[];function walk(n){if(!n.derived&&["tab","group"].includes(n.subject.kind))rows.push([key({subject:n.subject,edge_parent:n.edge_parent}),`${n.title} · ${n.edge_parent?locationLabel(n.edge_parent):"원본을 따라 표시"}`]);n.children.forEach(walk);}if(frame.sidebar)walk(frame.sidebar);
 options("relation-source",rows);options("relation-target",[...Object.values(state.workspaces).map(w=>[key({kind:"workspace",id:w.id}),`Workspace · ${w.name}`]),...Object.values(state.groups).map(g=>[key({kind:"group",id:g.id}),`Group · ${g.name}`])]);
 $("relation-apply").disabled=!rows.length;renderDestination();
}
function renderTagEditor(){
 const items=subjects();if(!selectedSubject||!items.some(s=>equal(s,selectedSubject)))selectedSubject=items[0]??null;
 options("tag-subject",items.map(s=>[key(s),locationLabel(s)]),selectedSubject?key(selectedSubject):undefined);
 options("tag-choice",Object.values(state.tags).map(t=>[t.id,`#${t.name}`]));
 $("attached-tags").replaceChildren(...state.taggings.filter(t=>equal(t.subject,selectedSubject)).map(t=>btn(`#${state.tags[t.tag].name} ×`,()=>dispatch({op:"tag.detach",tag:t.tag,subject:t.subject},"태그 연결 제거"))));
 $("attach").disabled=!selectedSubject||!Object.keys(state.tags).length;$("new-tag").disabled=!selectedSubject;
}
function scopeChoices(){
 const found=new Map();function walk(n){if(n.subject.kind!=="tab"&&!n.derived)found.set(key(n.subject),n.subject);n.children.forEach(walk);}
 if(frame.sidebar)walk(frame.sidebar);
 const v=currentView();for(const rule of [...(v?.policy.filters??[]),...(v?.policy.grouping??[])])if(rule.scope)found.set(key(rule.scope),rule.scope);
 return [...found.values()].map(s=>[key(s),locationLabel(s)]);
}
function replaceRules(filters,grouping,label){const view=currentView();if(view)dispatch({op:"view.rules",view:view.id,filters,grouping},label);}
function renderRules(){
 const view=currentView(),scopes=scopeChoices();options("filter-scope",[["null","현재 구조의 최상위"],...scopes]);options("group-scope",scopes);
 tagChecks("filter-tags");tagChecks("group-tags");
 $("apply-filter").disabled=!view||!Object.keys(state.tags).length;$("apply-group").disabled=!view||!scopes.length||!Object.keys(state.tags).length;
 $("filter-list").replaceChildren(...(view?.policy.filters??[]).map((r,i)=>{const n=node("div");n.append(node("span",`${r.scope?title(r.scope):"최상위"}: ${r.tags.map(t=>`#${state.tags[t].name}`).join(" & ")}${r.branch?" · 하위 포함":""}`),btn("지우기",()=>replaceRules(view.policy.filters.filter((_,j)=>i!==j),view.policy.grouping,"필터 제거")));return n;}));
 $("group-list").replaceChildren(...(view?.policy.grouping??[]).map((r,i)=>{const n=node("div");n.append(node("span",`${title(r.scope)}: ${r.tags.map(t=>`#${state.tags[t].name}`).join(" / ")}`),btn("지우기",()=>replaceRules(view.policy.filters,view.policy.grouping.filter((_,j)=>i!==j),"묶기 규칙 제거")));return n;}));
}
function renderSidebar(){
 options("active-view",[["","표시 안 함"],...Object.values(state.views).map(v=>[v.id,v.name])],state.surface.active_view??"");
 const scopes=[...Object.values(state.projects).map(p=>[{kind:"project",id:p.id},`Project · ${p.name}`]),...Object.values(state.groups).map(g=>[{kind:"group",id:g.id},`Group · ${g.name}`]),...Object.values(state.workspaces).map(w=>[{kind:"workspace",id:w.id},`Workspace · ${w.name}`])];
 const view=currentView();if(view?.scope.kind==="tabs")scopes.push([view.scope,"명시한 작업 목록"]);
 options("view-scope",scopes.map(([s,t])=>[key(s),t]),view?key(view.scope):undefined);$("view-scope").disabled=!view;
 options("basis",[[key({kind:"organization"}),"작성한 구조"],[key({kind:"origin"}),"원래 실행 출처"],[key({kind:"flat"}),"작업 목록"],...Object.values(state.groups).map(g=>[key({kind:"group",id:g.id}),`Group 관계 · ${g.name}`])],view?key(view.basis):undefined);$("basis").disabled=!view;
 $("structure-reset").disabled=!view;$("clear-rules").disabled=!view;
 $("registered-count").textContent=`Tab ${Object.keys(state.tabs).length}`;
 const tree=node("ul",undefined,"tree");if(frame.sidebar)tree.append(renderTree(frame.sidebar));else tree.append(node("li","활성 View를 선택하세요."));$("structure").replaceChildren(tree);
 renderTagEditor();renderRules();renderRelations();
 $("hidden-list").replaceChildren(...(view?.hidden??[]).map(tab=>btn(`${state.tabs[tab]?.title??tab} 다시 표시`,()=>dispatch([{op:"view.show",view:view.id,tab},{op:"view.focus",view:view.id,tab}],`${tab} 다시 표시`))));
}
function position(el,rect,origin={x:0,y:0}){Object.assign(el.style,{left:`${(rect.x-origin.x)*CW}px`,top:`${(rect.y-origin.y)*CH}px`,width:`${rect.cols*CW}px`,height:`${rect.rows*CH}px`});}
function clearGhost(){document.querySelectorAll(".drop-mark").forEach(n=>n.remove());}
function ghost(rect){clearGhost();if(!rect)return;const g=node("div",undefined,"drop-mark");position(g,rect);$("canvas").append(g);}
function zoneAt(e,body){const x=(e.clientX-body.left)/body.width,y=(e.clientY-body.top)/body.height;const near=[x,1-x,y,1-y];return ["left","right","above","below"][near.indexOf(Math.min(...near))];}
function moveCommand(tab,target,zone,view=state.surface.active_view){return {op:"layout.split",view,tab,beside:target,axis:["left","right"].includes(zone)?"horizontal":"vertical",ratio_millis:500,before:["left","above"].includes(zone)};}
function preview(commands){
 const result=rpc({action:"query",state,query:{op:"state.preview",commands,...canvas}});
 if(result.outcome!=="ok"){clearGhost();tell(`${result.error.code}: ${result.error.message}`,true);return null;}
 return result.answer;
}
function placementCommands(tab,target,zone,source){
 const view=source?.view??state.surface.active_view,ops=[];
 if(source?.anchor)ops.push({op:"layout.move_context",view,anchor:source.anchor,beside:target,axis:["left","right"].includes(zone)?"horizontal":"vertical",ratio_millis:500,before:["left","above"].includes(zone)});
 else{if(state.views[view].hidden.includes(tab))ops.push({op:"view.show",view,tab});ops.push(moveCommand(tab,target,zone,view));}
 return ops;
}
function previewMove(tab,target,zone,source){
 if(!target||(!source?.anchor&&tab===target)){clearGhost();return;}
 const result=preview(placementCommands(tab,target,zone,source));if(!result)return;
 const candidate=result.frame;let c=source?.anchor?Object.values(candidate.contexts).find(c=>c.anchor===source.anchor):candidate.contexts[candidate.placements[tab]?.context];
 if(!c){clearGhost();tell("후보는 현재 크기에서 표시되지 않습니다. 화면을 넓혀 확인하세요.");return;}
 ghost(source?.anchor?c.area:c.body);const parent=candidate.contexts[c.parent];
 $("preview-json").textContent=pretty(result);
 tell(`${c.name} → ${parent?.name??"선택 영역"} · core 후보 ${c.body.cols}×${c.body.rows} · 놓기/Enter 반영`);
}
function place(tab,target,zone,source){
 if(!state.surface.active_view||!target)return;
 if(!source?.anchor&&tab===target){cancelTransient();renderMode();tell("현재 위치입니다. 모델을 변경하지 않았습니다.");return;}
 const ops=placementCommands(tab,target,zone,source);
 dispatch(ops,`${source?.anchor?"영역":tab} 배치 이동`);
}
function contextElement(c,parentBody,origin){
 const el=node("div",undefined,`context ${c.work?"work":"container"}${c.work===frame.input_target?" focused":""}${!c.work&&equal(c.subject,selectedSubject)?" selected-scope":""}`);
 el.dataset.context=c.id;el.dataset.name=c.name;if(c.work&&has(frame.placements,c.work))el.dataset.work=c.work;
 position(el,c.area,origin);const body=node("div",undefined,"context-body");body.style.width=`${c.body.cols*CW}px`;body.style.height=`${c.body.rows*CH}px`;el.append(body);
 if(c.work&&has(frame.placements,c.work)){
  const p=frame.placements[c.work];body.append(node("div",`작업 ${c.work}\n${p.source.machine} / ${p.workspace}\n샘플 표시 · 실제 출력 없음`,"sample"));
  body.onclick=()=>focusWork(c.work);
  body.addEventListener("dragover",e=>{if(!dragged)return;e.preventDefault();e.stopPropagation();const z=zoneAt(e,body.getBoundingClientRect());previewMove(dragged.tab,c.work,z,dragged);});
  body.addEventListener("drop",e=>{e.preventDefault();e.stopPropagation();const held=dragged;clearGhost();if(held)place(held.tab,c.work,zoneAt(e,body.getBoundingClientRect()),held);dragged=null;});
 }
 const work=node("div",undefined,"own-workzone");work.style.top=`${(c.workzone.y-c.area.y)*CH}px`;work.style.width=`${c.workzone.cols*CW}px`;work.style.height=`${c.workzone.rows*CH}px`;
 if(c.workzone.rows>=2){
  const actions=node("div",undefined,"work-actions");actions.style.height=`${CH}px`;actions.style.width="100%";
  if(c.work){actions.append(btn("이동",()=>{layoutMode=true;moving={tab:c.work,target:c.work,zone:0,view:state.surface.active_view};renderMode();$("canvas").focus();}),btn("숨김",()=>dispatch({op:"view.hide",view:state.surface.active_view,tab:c.work},`${c.work} 표시 숨김`)));}
  else {const folded=c.folded;actions.append(btn(folded?"펼침":"접기",()=>dispatch({op:"view.fold_occurrence",view:state.surface.active_view,anchor:c.anchor,folded:!folded},`${c.name} ${folded?"펼치기":"접기"}`)));if(c.role.kind==="derived")actions.append(btn("묶기 기준",()=>editDerived(c.role.rule)));else actions.append(btn("보기",()=>{chooseSubject(c.subject);$("filter-scope").value=key(c.subject);$("group-scope").value=key(c.subject);$("filter-form").closest("details").open=true;}));}
  if(c.role.kind!=="derived")actions.append(btn("태그",()=>{chooseSubject(c.subject);$("tag-subject").focus();}));work.append(actions);
 }
 if(c.workzone.rows>=3){const size=node("div",`본문 ${c.body.cols}×${c.body.rows} · 연결 없음`,"size-line");size.style.top=`${CH}px`;work.append(size);}
 if(c.identity){const identity=node("div",undefined,"identity");identity.style.top=`${(c.identity.y-c.workzone.y)*CH}px`;identity.style.height=`${CH}px`;identity.dataset.owner=c.id;identity.dataset.focusKey=`identity-${c.id}`;identity.tabIndex=0;identity.setAttribute("role","button");identity.onkeydown=e=>{if(!layoutMode&&(e.key==="Enter"||e.key===" ")){e.preventDefault();e.stopPropagation();c.role.kind==="derived"?editDerived(c.role.rule):c.work?focusWork(c.work):chooseSubject(c.subject);}};identity.title=locationLabel(c.subject);identity.append(node("span",c.name,"name"),node("span",c.work??c.subject.kind,"code"));identity.onclick=()=>c.role.kind==="derived"?editDerived(c.role.rule):c.work?focusWork(c.work):chooseSubject(c.subject);if(c.work)startDrag(identity,c.work);else startDrag(identity,{anchor:c.anchor,subject:c.subject,derived:c.role.kind==="derived"});work.append(identity);}
 el.append(work);parentBody.append(el);
 for(const child of Object.values(frame.contexts).filter(x=>x.parent===c.id))contextElement(child,body,c.body);
}
function previewResize(d,ratio){
 const command={op:"layout.resize",view:state.surface.active_view,path:d.path,ratio_millis:ratio};
 const result=preview([command]);if(!result)return;
 const next=result.frame.dividers.find(x=>equal(x.path,d.path));ghost(next?.rect);$("preview-json").textContent=pretty(result);
 tell(`크기 미리보기 ${ratio}/1000 · Enter/놓기 반영 · Esc 취소 · 아직 상태 변경 없음`);
}
function renderFrame(){
 canvas=measure();frame=query("display.show",canvas);
 const stage=$("canvas");stage.style.width=`${canvas.cols*CW}px`;stage.style.height=`${canvas.rows*CH}px`;stage.replaceChildren();
 if(frame.root)contextElement(frame.contexts[frame.root],stage,{x:0,y:0});else stage.append(node("div","표시 중인 View가 없습니다.\n왼쪽에서 하나를 선택하세요.","empty"));
 for(const d of frame.dividers){const el=node("div",undefined,`divider ${d.axis}`);position(el,d.rect);el.title=`분할 비율 ${d.ratio_millis}/1000`;el.dataset.divider=key(d.path);
  el.addEventListener("pointerdown",e=>{e.preventDefault();e.stopPropagation();el.setPointerCapture(e.pointerId);pointerDrag={divider:d,ratio:d.ratio_millis,pointer:e.pointerId};});
  el.addEventListener("pointermove",e=>{if(!pointerDrag||pointerDrag.pointer!==e.pointerId)return;const box=stage.getBoundingClientRect(),axis=d.axis==="horizontal";const cell=Math.floor((axis?e.clientX-box.left:e.clientY-box.top)/(axis?CW:CH));const start=axis?d.area.x:d.area.y,length=axis?d.area.cols:d.area.rows;const ratio=Math.max(1,Math.min(999,Math.round((cell-start)*1000/Math.max(1,length-1))));pointerDrag.ratio=ratio;previewResize(d,ratio);});
  el.addEventListener("pointerup",e=>{const held=pointerDrag;if(!held||held.pointer!==e.pointerId)return;pointerDrag=null;clearGhost();dispatch({op:"layout.resize",view:state.surface.active_view,path:d.path,ratio_millis:held.ratio},"분할 비율 반영");});
  el.addEventListener("pointercancel",()=>{pointerDrag=null;clearGhost();});stage.append(el);
 }
 $("display-count").textContent=`등록 ${Object.keys(state.tabs).length} · 선택 범위 ${frame.selected_tabs.length} · 표시 ${Object.keys(frame.placements).length} · 입력 대상 ${frame.input_target??"없음"}`;
 $("canvas-label").textContent=`${canvas.cols}×${canvas.rows}칸 · revision ${state.revision}`;
 $("frame-json").textContent=pretty(frame);
 $("projection-notices").textContent=frame.notices.length?`표시 조정: ${frame.notices.map(n=>n.code).join(", ")}`:frame.omitted_contexts.length?`좁은 화면: 조상 ${frame.omitted_contexts.length}개는 사이드바에서 탐색`:"";
 const all=frame.selected_tabs.filter(t=>!currentView()?.hidden.includes(t));options("move-tab",all.map(t=>[t,`${t} · ${state.tabs[t].title}`]),currentSurface().focus);const targets=Object.keys(frame.placements);const prior=$("target-tab").value;options("target-tab",targets.map(t=>[t,`${t} · ${state.tabs[t].title}`]),prior&&prior!==$("move-tab").value?prior:targets.find(t=>t!==$("move-tab").value));
 for(const id of ["place-right","place-below","swap"])$(id).disabled=all.length<2||!Object.keys(frame.placements).length||$("move-tab").value===$("target-tab").value;$("detach").disabled=!all.length;
 renderLayoutActions();renderMode();
}
function layoutTabs(l){if(!l)return [];if(l.kind==="tab")return[l.tab];if(l.kind==="scope")return layoutTabs(l.content);if(l.kind==="split")return[...layoutTabs(l.first),...layoutTabs(l.second)];return l.children.flatMap(layoutTabs);}
function renderLayoutActions(){
 const scopes=Object.values(frame.contexts).filter(c=>!c.work&&c.id!==frame.root);
 options("context-move",scopes.map(c=>[c.anchor,c.name]));$("context-move-start").disabled=!scopes.length;
 const selected=new Set([...$("stack-tabs").selectedOptions].map(o=>o.value));
 const ids=frame.selected_tabs.filter(id=>!currentView()?.hidden.includes(id));
 $("stack-tabs").replaceChildren(...ids.map(id=>{const o=node("option",state.tabs[id].title);o.value=id;o.selected=selected.has(id);return o;}));
 $("stack-apply").disabled=!ids.length;$("zoom").disabled=!ids.length;
 const tab=$("move-tab").value;const targets=Object.values(state.views).filter(v=>v.id!==state.surface.active_view).filter(v=>{try{return query("view.show",{id:v.id}).selected_tabs.includes(tab);}catch{return false;}});
 options("transfer-view",targets.map(v=>[v.id,v.name]));$("transfer").disabled=!tab||!targets.length;
}
function renderMode(){
 $("layout-mode").textContent=layoutMode?"배치 모드 종료":"배치 모드";
 $("mode-label").textContent=moving?`이동 ${moving.tab??"선택 영역"} → ${moving.target} / ${spaces[moving.zone]} · Enter 반영`:resizing?`크기 ${resizing.ratio}/1000 · Enter 반영`:layoutMode?`배치 탐색 ${layoutSelection??"없음"} · m 이동 · r 크기 · Enter 선택 · Esc 종료`:`일반 선택 · ${currentView()?.policy.structural?"구조 기준 배치":"직접 배치"} · 이름은 하단`;
 if(moving)previewMove(moving.tab,moving.target,spaces[moving.zone],moving);
}
const guides=[
 ["같은 코어로 한 화면을 계산합니다","사이드바의 관계와 실제 표시 자리는 다릅니다. 지금 보이는 작업과 크기는 Rust 코어의 한 배치표입니다."],
 ["원하는 대상에 새 태그를 붙입니다","API 묶음에 #출시를 붙였습니다. 그 안의 작업에 태그를 복사하지 않았습니다.",[{op:"tag.create",id:"release",name:"출시"},{op:"tag.attach",tag:"release",subject:{kind:"group",id:"api"}}]],
 ["최상위 태그 필터로 작업을 고릅니다","#긴급 작업 a/c를 남기면서 API/UI 경로는 보존합니다. 원본 작업과 관계는 그대로입니다.",[{op:"view.rules",view:"main",filters:[{scope:null,tags:["urgent"],branch:false}],grouping:[]}]],
 ["하위 묶기는 해당 범위에만 적용합니다","API 아래에서 #긴급/#검토로 묶었습니다. 최상위 필터와 함께 적용되며 UI 쪽 관계는 바뀌지 않습니다.",[{op:"view.rules",view:"main",filters:[{scope:null,tags:["urgent"],branch:false}],grouping:[{scope:{kind:"group",id:"api"},tags:["urgent","review"]}]}]],
 ["조건을 풀면 같은 작업들이 돌아옵니다","원본 작업을 재생성하지 않습니다. 부모와 자식은 각자의 Workzone과 맨 아래 이름을 가집니다.",[{op:"view.rules",view:"main",filters:[],grouping:[]}]],
 ["같은 작업의 자리만 옮깁니다","a를 c 옆으로 옮겼습니다. 이전 위치에 사본이 남지 않으며 Group과 native 참조는 그대로입니다.",[{op:"layout.split",view:"main",tab:"a",beside:"c",axis:"horizontal",ratio_millis:500,before:false},{op:"view.focus",view:"main",tab:"a"}]],
 ["좁은 화면은 같은 배치의 투영입니다","표시 가능한 작업만 보이고 그 본문의 크기를 따릅니다. 저장된 Layout과 revision은 화면 폭만으로 바뀌지 않습니다.","narrow"],
 ["표시에서 숨겨도 작업은 남습니다","a의 표시를 숨깁니다. 원본 Tab과 실행 참조는 삭제하지 않습니다.",[{op:"view.hide",view:"main",tab:"a"}]],
 ["다시 보일 때 현재 크기를 계산합니다","자동 폭으로 돌아와 같은 a를 표시했습니다. JSON을 내려받아 CLI에서 같은 상태와 화면을 읽을 수 있습니다.",[{op:"view.show",view:"main",tab:"a"},{op:"view.focus",view:"main",tab:"a"}]]
];
function renderGuide(){const g=guides[guide];$("guide-step").textContent=g?`안내 ${guide}/${guides.length-1}`:"자유 조작";$("guide-title").textContent=g?.[0]??"관계와 표시를 직접 조작하고 있습니다";$("guide-copy").textContent=g?.[1]??"태그, 보기 규칙, 작업 이동과 화면 폭을 바꿔 보세요. 명령과 상태/크기를 아래에서 확인할 수 있습니다.";$("next").disabled=!g||guide===guides.length-1;$("next").textContent=guide===guides.length-1?"안내 완료":"다음 동작";}
function renderAll(){const focus=document.activeElement?.dataset.focusKey;renderFrame();renderSidebar();renderGuide();$("state-json").textContent=pretty(state);if(focus)[...document.querySelectorAll("[data-focus-key]")].find(x=>x.dataset.focusKey===focus)?.focus({preventScroll:true});}
function reset(){cancelTransient();const initial=rpc({action:"init"});const result=rpc({action:"apply",state:initial.state,commands:seed});if(result.outcome!=="ok")throw Error(result.error.message);state=result.state;guide=0;layoutMode=false;fixedCols=null;selectedSubject={kind:"project",id:"p"};pendingDestination=null;sidebarFolded.clear();layoutSelection=null;document.querySelectorAll("#filter-tags input,#group-tags input,#branch-filter").forEach(n=>{n.checked=false;});$("filter-scope").value="null";$("group-scope").value="";$("rows").value=36;renderAll();$("command-json").textContent=pretty(seed);tell("샘플을 불러왔습니다. 실제 작업을 실행하지 않았습니다.");$("invariants").replaceChildren(node("span","작업 ID당 표시 자리 최대 1"),node("span","크기 계산·구조 변경: 동일한 Rust 코어"));}
function geometryChange(){if(!ready)return;cancelTransient();renderFrame();renderSidebar();tell(`화면 ${canvas.cols}×${canvas.rows} 투영 · 상태 revision ${state.revision} 유지`);}
$("active-view").onchange=e=>dispatch({op:"view.activate",id:e.target.value||null},"활성 View 선택");
$("view-scope").onchange=e=>dispatch({op:"view.scope",view:state.surface.active_view,scope:JSON.parse(e.target.value)},"선택 범위 변경");
$("basis").onchange=e=>dispatch({op:"view.basis",view:state.surface.active_view,basis:JSON.parse(e.target.value)},"같은 범위의 표시 기준 변경");
$("relation-apply").onclick=()=>relationApply(JSON.parse($("relation-source").value),JSON.parse($("relation-target").value));
$("destination-view").onclick=()=>{if(pendingDestination)dispatch({op:"view.scope",view:state.surface.active_view,scope:pendingDestination},"목적지 범위 보기");};
$("structure-reset").onclick=()=>dispatch({op:"view.structure",view:state.surface.active_view},"구조대로 다시 배치");
$("clear-rules").onclick=()=>replaceRules([],[],"보기 조건 제거");
$("tag-subject").onchange=e=>{selectedSubject=JSON.parse(e.target.value);renderTagEditor();renderFrame();};
$("attach-form").onsubmit=e=>{e.preventDefault();if(selectedSubject)dispatch({op:"tag.attach",tag:$("tag-choice").value,subject:selectedSubject},"태그 붙이기");};
$("new-tag-form").onsubmit=e=>{e.preventDefault();if(!selectedSubject)return;const id=unique("tag",state.tags);const r=dispatch([{op:"tag.create",id,name:$("new-tag-name").value.trim()},{op:"tag.attach",tag:id,subject:selectedSubject}],"새 태그 만들고 붙이기");if(r.outcome==="ok")$("new-tag-name").value="";};
$("filter-form").onsubmit=e=>{e.preventDefault();const v=currentView();if(!v)return;const scope=JSON.parse($("filter-scope").value),tags=checks("filter-tags");replaceRules([...v.policy.filters.filter(r=>!equal(r.scope,scope)),{scope,tags,branch:$("branch-filter").checked}],v.policy.grouping,"범위별 필터 적용");};
$("group-form").onsubmit=e=>{e.preventDefault();const v=currentView();if(!v)return;const scope=JSON.parse($("group-scope").value),tags=checks("group-tags");replaceRules(v.policy.filters,[...v.policy.grouping.filter(r=>!equal(r.scope,scope)),{scope,tags}],"하위 묶기 적용");};
$("wide").onclick=()=>{fixedCols=null;geometryChange();};$("narrow").onclick=()=>{fixedCols=40;geometryChange();};$("rows").onchange=geometryChange;
$("place-right").onclick=()=>place($("move-tab").value,$("target-tab").value,"right");$("place-below").onclick=()=>place($("move-tab").value,$("target-tab").value,"below");
$("move-tab").onchange=$("target-tab").onchange=()=>{for(const id of ["place-right","place-below","swap"])$(id).disabled=!$("move-tab").value||!$("target-tab").value||$("move-tab").value===$("target-tab").value;renderLayoutActions();};
$("context-move-start").onclick=()=>{layoutMode=true;layoutSelection=frame.input_target??Object.keys(frame.placements)[0];moving={anchor:$("context-move").value,target:layoutSelection,zone:0,view:state.surface.active_view};renderMode();$("canvas").focus();};
$("stack-apply").onclick=()=>dispatch({op:"layout.stack",view:state.surface.active_view,tabs:[...$("stack-tabs").selectedOptions].map(o=>o.value)},"선택한 작업만 겹쳐 보기");
$("zoom").onclick=()=>dispatch({op:"view.zoom",view:state.surface.active_view,tab:$("move-tab").value},"선택한 작업 크게 보기");
$("zoom-reset").onclick=()=>dispatch({op:"view.zoom",view:state.surface.active_view,tab:null},"저장된 배치 다시 표시");
$("transfer").onclick=()=>dispatch({op:"layout.transfer",from:state.surface.active_view,to:$("transfer-view").value,tab:$("move-tab").value,activate:true},"같은 작업을 다른 보기로 옮기고 열기");
$("swap").onclick=()=>dispatch({op:"layout.swap",view:state.surface.active_view,first:$("move-tab").value,second:$("target-tab").value},"자리 교환");
$("detach").onclick=()=>{const id=unique("view",state.views),tab=$("move-tab").value;dispatch([{op:"layout.detach",view:state.surface.active_view,tab,new_view:id,name:`${state.tabs[tab].title} 보기`},{op:"view.activate",id}],"같은 작업을 새 View로 이동");};
$("layout-mode").onclick=()=>{layoutMode=!layoutMode;layoutSelection=frame.input_target??Object.keys(frame.placements)[0];cancelTransient();renderMode();$("canvas").focus();};
document.addEventListener("keydown",e=>{
 if(!ready||(e.target instanceof Element&&e.target.closest("input,select,textarea,[contenteditable]")))return;
 if(e.ctrlKey&&e.key==="\\"){e.preventDefault();leaderUntil=Date.now()+3000;tell("leader · g: 배치 모드 · Esc: 취소");return;}
 if(leaderUntil>Date.now()&&e.key==="g"){e.preventDefault();leaderUntil=0;layoutMode=true;layoutSelection=frame.input_target??Object.keys(frame.placements)[0];renderMode();$("canvas").focus();return;}
 if(!layoutMode)return;
 if(e.ctrlKey&&e.key.toLowerCase()==="c"){e.preventDefault();if(moving||resizing||pointerDrag)cancelTransient();else layoutMode=false;renderMode();return;}
 if(e.ctrlKey||e.metaKey||e.altKey)return;
 const direction={ArrowLeft:"left",h:"left",ArrowRight:"right",l:"right",ArrowUp:"up",k:"up",ArrowDown:"down",j:"down"}[e.key];
 if(e.key==="Escape"){e.preventDefault();if(moving||resizing||pointerDrag)cancelTransient();else layoutMode=false;renderMode();return;}
 if(e.key==="m"){e.preventDefault();if(layoutSelection)moving={tab:layoutSelection,target:layoutSelection,zone:0,view:state.surface.active_view};renderMode();return;}
 if(e.key==="r"){e.preventDefault();const c=frame.contexts[frame.placements[layoutSelection]?.context];const ds=frame.dividers.filter(d=>c&&d.path.every((n,i)=>c.path[i]===n)).sort((a,b)=>b.path.length-a.path.length);if(ds[0])resizing={divider:ds[0],ratio:ds[0].ratio_millis};else tell("표시 중인 분할선이 없습니다. 폭을 넓혀 보세요.");renderMode();return;}
 if(resizing&&(direction||["+","-","="].includes(e.key))){e.preventDefault();const change=["left","up"].includes(direction)||e.key==="-"?-50:50;resizing.ratio=Math.max(1,Math.min(999,resizing.ratio+change));previewResize(resizing.divider,resizing.ratio);renderMode();return;}
 if(moving&&e.key==="Tab"){e.preventDefault();moving.zone=(moving.zone+(e.shiftKey?3:1))%4;renderMode();return;}
 if(direction){e.preventDefault();const from=moving?.target??layoutSelection;if(!from)return;const next=query("display.neighbor",{...canvas,tab:from,direction});if(next){if(moving){moving.target=next;renderMode();}else{layoutSelection=next;renderMode();tell(`배치 탐색: ${state.tabs[next].title} · Enter로 선택`);}}else tell("그 방향에 표시된 이웃 작업이 없습니다.");return;}
 if(e.key==="Enter"){e.preventDefault();if(moving){const m=moving;place(m.tab,m.target,spaces[m.zone],m);}else if(resizing){const r=resizing;dispatch({op:"layout.resize",view:state.surface.active_view,path:r.divider.path,ratio_millis:r.ratio},"키보드 크기 조절");}else{layoutMode=false;if(layoutSelection)focusWork(layoutSelection);renderMode();}}
});
$("raw-run").onclick=()=>{const raw=$("raw").value;commit({action:"apply_json",state,command_json:raw},"JSON 명령",raw);};
$("next").onclick=()=>{if(guide<0||guide>=guides.length-1)return;const g=guides[++guide];if(g[2]==="narrow"){fixedCols=40;geometryChange();renderGuide();}else{if(guide===guides.length-1)fixedCols=null;dispatch(g[2],g[0],true);}};
$("reset").onclick=reset;$("guide-reset").onclick=reset;
$("export").onclick=()=>{const url=URL.createObjectURL(new Blob([pretty(state)+"\n"],{type:"application/json"}));const a=node("a");a.href=url;a.download=`monolex-model-v3-r${state.revision}.json`;document.body.append(a);a.click();a.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);tell("현재 모델 JSON 다운로드 요청 · 앱 저장소 쓰기 없음");};
$("import").onchange=async e=>{const file=e.target.files[0];if(!file)return;try{commit({action:"load",snapshot:await file.text()},"snapshot 불러오기",{action:"load",file:file.name});}catch(error){tell(error.message,true);}e.target.value="";};
try{
 const bytes=Uint8Array.from(atob($("model-wasm").textContent.trim()),c=>c.charCodeAt(0));const module=await WebAssembly.compile(bytes);engine=(await WebAssembly.instantiate(module,{})).exports;
 for(const id of ["export","import","reset","next","guide-reset","wide","narrow","rows","layout-mode","new-tag-name","raw-run"])$(id).disabled=false;
 $("build-info").textContent=pretty({...meta,wasm_imports:[],native_connections:0});ready=true;reset();$("engine").textContent="Rust 코어 실행 중 · 표시 배치표 1개";
 new ResizeObserver(()=>{if(scheduled||!ready)return;scheduled=true;requestAnimationFrame(()=>{scheduled=false;const next=measure();if(!equal(next,canvas))geometryChange();});}).observe($("stage-host"));
}catch(error){ready=false;document.querySelectorAll("button,input,select,textarea").forEach(n=>n.disabled=true);$("engine").textContent=error.message;$("engine").className="failed";tell("모델 엔진을 열지 못했습니다. WebAssembly를 지원하는 브라우저에서 다시 여세요.",true);}
})();
