"use strict";
const assert=require("node:assert/strict"),fs=require("node:fs"),path=require("node:path"),crypto=require("node:crypto");
const {pathToFileURL}=require("node:url"),{spawnSync}=require("node:child_process");
const {chromium}=require(process.env.PLAYWRIGHT_MODULE);
const [html,output,cli]=process.argv.slice(2);fs.mkdirSync(output,{recursive:true});
const sha=p=>crypto.createHash("sha256").update(fs.readFileSync(p)).digest("hex");
const report={host:"build-host",html,html_sha256:sha(html),cli_sha256:sha(cli),scenarios:[],errors:[],requests:[],started:new Date().toISOString()};let browser;
(async()=>{
 browser=await chromium.launch({executablePath:"/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",headless:true});
 const context=await browser.newContext({viewport:{width:1440,height:1100},acceptDownloads:true}),page=await context.newPage();
 page.on("pageerror",e=>report.errors.push(e.message));page.on("request",r=>{if(/^https?:/.test(r.url()))report.requests.push(r.url());});
 await page.goto(pathToFileURL(html).href);await page.waitForFunction(()=>document.getElementById("engine").textContent.includes("실행 중"));
 const state=async()=>JSON.parse(await page.locator("#state-json").textContent());
 const frame=async()=>JSON.parse(await page.locator("#frame-json").textContent());
 const raw=async value=>{await page.locator(".raw").evaluate(e=>e.open=true);await page.locator("#raw").fill(typeof value==="string"?value:JSON.stringify(value));await page.locator("#raw-run").click();};
 const check=async(name,fn)=>{await fn();report.scenarios.push({name,outcome:"passed"});};
 const reset=async()=>{await page.locator("#reset").click();await page.locator("#wide").click();};
 const subject=(kind,id)=>JSON.stringify({id,kind});
 const uniqueDisplay=async()=>{
  const f=await frame();const shown=await page.locator("#canvas [data-work]").evaluateAll(ns=>ns.map(n=>n.dataset.work));
  assert.equal(new Set(shown).size,shown.length);assert.deepEqual(shown.sort(),Object.keys(f.placements).sort());
  for(const [id,p] of Object.entries(f.placements)){assert.equal(p.tab,id);assert(p.body.cols>0&&p.body.rows>0);}
 };
 const initial=await state();
 const preview=async()=>JSON.parse(await page.locator("#preview-json").textContent());
 const startDrop=async(source,target,zone)=>{
  const sb=await source.boundingBox(),tb=await target.boundingBox();
  await page.mouse.move(sb.x+sb.width/2,sb.y+sb.height/2);await page.mouse.down();
  await page.mouse.move(sb.x+sb.width/2+8,sb.y+sb.height/2+4,{steps:3});
  const x=zone==="right"?tb.x+tb.width-3:tb.x+tb.width/2,y=zone==="below"?tb.y+tb.height-3:tb.y+tb.height/2;
  await page.mouse.move(x,y,{steps:8});await page.mouse.move(x+1,y);await page.mouse.move(x,y);
  await page.waitForFunction(()=>document.getElementById("preview-json").textContent.length>0);
 };

 await check("one active display, actual Rust projection, recursively owned bottom names",async()=>{
  assert.equal(initial.schema_version,3);assert.equal(initial.surface.active_view,"main");assert.equal(Object.keys((await frame()).placements).length,4);await uniqueDisplay();
  const ownership=await page.locator("#canvas .context").evaluateAll(nodes=>nodes.map(n=>{
   const zone=Array.from(n.children).find(e=>e.classList.contains("own-workzone"));const id=zone?.lastElementChild;
   return {owner:n.dataset.context,zoneLast:zone===n.lastElementChild,identityLast:!!id?.classList.contains("identity"),identityOwner:id?.dataset.owner};
  }));
  assert(ownership.every(x=>x.zoneLast&&x.identityLast&&x.owner===x.identityOwner));
  assert.equal(await page.locator("#canvas .pane-title,#canvas .tab-bar,#canvas input,#canvas textarea").count(),0);
  await page.screenshot({path:path.join(output,"desktop-initial.png"),fullPage:true});
 });
 await check("tag creation on a Group and branch filter do not copy tags to its works",async()=>{
  const api=Object.values((await frame()).contexts).find(c=>c.subject.kind==="group"&&c.subject.id==="api");
  await page.locator(`[data-context="${api.id}"] > .own-workzone`).getByRole("button",{name:"태그",exact:true}).click();
  assert.deepEqual(JSON.parse(await page.locator("#tag-subject").inputValue()),{kind:"group",id:"api"});
  await page.locator("#new-tag-name").fill("출시");await page.locator("#new-tag").click();
  const s=await state(),id=Object.keys(s.tags).find(k=>s.tags[k].name==="출시");assert(id);
  assert.deepEqual(s.taggings.filter(x=>x.tag===id),[{subject:{kind:"group",id:"api"},tag:id}]);
  await page.locator("#filter-form").evaluate(e=>e.closest("details").open=true);
  await page.locator(`#filter-tags input[value="${id}"]`).check();await page.locator("#branch-filter").check();await page.locator("#apply-filter").click();
  assert.deepEqual(Object.keys((await frame()).placements),["a","b"]);assert.deepEqual((await state()).tabs,initial.tabs);assert.deepEqual((await state()).groups,initial.groups);await uniqueDisplay();
 });
 await check("top filters keep authored paths and lower grouping stays in its scope",async()=>{
  await reset();await page.locator("#filter-form").evaluate(e=>e.closest("details").open=true);
  await page.locator("#filter-tags input[value=urgent]").check();await page.locator("#branch-filter").uncheck();await page.locator("#apply-filter").click();
  assert.deepEqual(Object.keys((await frame()).placements),["a","c"]);
  const before=await state();await page.locator("#group-form").evaluate(e=>e.closest("details").open=true);
  await page.locator("#group-scope").selectOption(subject("group","api"));await page.locator("#group-tags input[value=urgent]").check();await page.locator("#group-tags input[value=review]").check();await page.locator("#apply-group").click();
  const f=await frame();assert.deepEqual(Object.keys(f.placements),["a","c"]);assert.deepEqual((await state()).groups,before.groups);
  const scopes=Object.values(f.contexts).filter(c=>!c.work).map(c=>c.subject.id);assert(scopes.includes("api")&&scopes.includes("ui"));await uniqueDisplay();
 });
 await check("repeated selection changes neither work identity nor placement count",async()=>{
  await reset();await page.locator('[data-work="b"] > .own-workzone > .identity').focus();await page.keyboard.press("Enter");assert.equal((await state()).surface.views.main.focus,"b");
  await page.locator('[data-work="a"] > .own-workzone > .identity').click();const s=await state();
  await page.locator('[data-work="a"] > .own-workzone > .identity').click();assert.deepEqual(await state(),s);await uniqueDisplay();
 });
 await check("bottom identity drag moves one placement and keeps authored relationships",async()=>{
  await reset();const before=await state();const target=page.locator('[data-work="c"] > .context-body'),box=await target.boundingBox();
  await page.locator('[data-work="a"] > .own-workzone > .identity').dragTo(target,{targetPosition:{x:box.width-3,y:Math.floor(box.height/2)}});
  const s=await state();assert(s.revision>before.revision);assert.deepEqual(s.tabs,before.tabs);assert.deepEqual(s.groups,before.groups);
  assert.equal(s.views.main.policy.structural,false);await uniqueDisplay();
 });
 await check("actual drag ghost equals committed core body for controls and both prior counterexamples",async()=>{
  for(const [source,target,zone] of [["a","b","right"],["a","c","below"],["b","c","right"]]){
   await reset();const before=await state();
   await startDrop(page.locator(`[data-work="${source}"] > .own-workzone > .identity`),page.locator(`[data-work="${target}"] > .context-body`),zone);
   const candidate=await preview();assert.deepEqual(await state(),before);
   const rect=await page.locator(".drop-mark").evaluate(n=>({x:parseFloat(n.style.left)/8,y:parseFloat(n.style.top)/16,cols:parseFloat(n.style.width)/8,rows:parseFloat(n.style.height)/16}));
   assert.deepEqual(rect,candidate.frame.placements[source].body);
   await page.mouse.up();assert.deepEqual(await state(),candidate.state);assert.deepEqual(await frame(),candidate.frame);
   assert.deepEqual((await state()).groups,before.groups);await uniqueDisplay();
  }
 });
 await check("context drag carries its identity once and uses the same candidate",async()=>{
  await reset();const f=await frame(),api=Object.values(f.contexts).find(c=>c.subject.kind==="group"&&c.subject.id==="api");
  await startDrop(page.locator(`[data-context="${api.id}"] > .own-workzone > .identity`),page.locator('[data-work="c"] > .context-body'),"right");
  const candidate=await preview();await page.mouse.up();assert.deepEqual(await state(),candidate.state);assert.deepEqual(await frame(),candidate.frame);await uniqueDisplay();
 });
 await check("divider preview does not publish, release commits one ratio",async()=>{
  await reset();const f=await frame(),before=await state(),d=f.dividers[0];assert(d);
  const divider=page.locator(`[data-divider='${JSON.stringify(d.path)}']`),box=await divider.boundingBox();
  await page.mouse.move(box.x+box.width/2,box.y+box.height/2);await page.mouse.down();
  await page.mouse.move(box.x+box.width/2+24,box.y+box.height/2,{steps:3});assert.deepEqual(await state(),before);
  await page.mouse.up();assert.equal((await state()).revision,before.revision+1);assert.deepEqual((await state()).tabs,before.tabs);await uniqueDisplay();
 });
 await check("narrow projection follows the sole body size without changing saved layout",async()=>{
  await reset();const before=await state(),wide=await frame();await page.locator("#narrow").click();
  const narrow=await frame();assert.equal(Object.keys(narrow.placements).length,1);assert.equal(narrow.input_target,"a");assert.notDeepEqual(narrow.placements.a.body,wide.placements.a.body);assert.deepEqual(await state(),before);await uniqueDisplay();
  await page.locator("#wide").click();assert.deepEqual(await state(),before);assert.deepEqual(await frame(),wide);
 });
 await check("keyboard neighbour, move and commit use the same core",async()=>{
  await reset();await page.locator("#layout-mode").click();await page.keyboard.press("ArrowRight");assert.equal((await state()).surface.views.main.focus,"a","layout navigation does not change input focus");
  await page.keyboard.press("m");await page.keyboard.press("ArrowLeft");await page.keyboard.press("Tab");const before=await state();await page.keyboard.press("Enter");
  assert((await state()).revision>before.revision);assert.deepEqual((await state()).tabs,initial.tabs);await page.keyboard.press("Escape");await uniqueDisplay();
 });
 await check("fold, hide and re-show preserve native declarations and own scope names",async()=>{
  await reset();let f=await frame();const api=Object.values(f.contexts).find(c=>c.subject.kind==="group"&&c.subject.id==="api");
  await page.locator(`[data-context="${api.id}"] > .own-workzone`).getByRole("button",{name:"접기",exact:true}).click();
  assert.equal(Object.keys((await frame()).placements).length,3);assert.deepEqual((await state()).tabs,initial.tabs);
  await reset();await page.locator('[data-work="a"] > .own-workzone').getByRole("button",{name:"숨김",exact:true}).click();assert(!(await frame()).placements.a);
  await page.locator("#hidden-list").evaluate(e=>e.closest("details").open=true);await page.locator("#hidden-list button").click();assert((await frame()).placements.a);await uniqueDisplay();
 });
 await check("activating another saved View replaces the single display",async()=>{
  await reset();const before=(await state()).tabs;await page.locator("#active-view").selectOption("project");
  assert.equal((await frame()).active_view,"project");assert.deepEqual((await state()).tabs,before);await uniqueDisplay();
  await page.locator("#active-view").selectOption("");assert.equal(await page.locator("#canvas [data-work]").count(),0);
  await page.locator("#active-view").selectOption("main");await uniqueDisplay();
 });
 await check("Workspace organization movement and scope/basis controls preserve source identity",async()=>{
  await reset();const original=await state();
  await page.locator("#relation-editor").evaluate(e=>e.open=true);
  const source=JSON.stringify({edge_parent:{id:"mac",kind:"workspace"},subject:{id:"api",kind:"group"}});
  await page.locator("#relation-source").selectOption(source);await page.locator("#relation-target").selectOption(subject("workspace","win"));await page.locator("#relation-apply").click();
  const moved=await state();assert.equal(moved.workspaces.mac.members.length,0);assert.deepEqual(moved.tabs,original.tabs);assert.deepEqual(moved.groups,original.groups);
  await page.locator("#view-scope").selectOption(subject("workspace","win"));const scope=(await state()).views.main.scope;
  for(const basis of ["origin","flat","organization"]){await page.locator("#basis").selectOption(JSON.stringify({kind:basis}));assert.deepEqual((await state()).views.main.scope,scope);assert.deepEqual(Object.keys((await frame()).placements),["a","b","c","d"]);}
 });
 await check("sidebar fold is navigation only and derived bucket actions edit the rule",async()=>{
  await reset();const before=await state(),beforeFrame=await frame();await page.locator(".tree-fold").first().click();assert.deepEqual(await state(),before);assert.deepEqual(await frame(),beforeFrame);
  await reset();await raw({op:"view.rules",view:"main",filters:[],grouping:[{scope:{kind:"group",id:"api"},tags:["urgent","review"]}]});
  const f=await frame(),bucket=Object.values(f.contexts).find(c=>c.role.kind==="derived");assert(bucket);
  const workzone=page.locator(`[data-context="${bucket.id}"] > .own-workzone`);
  assert.equal(await workzone.getByRole("button",{name:"태그",exact:true}).count(),0);
  const saved=await state();await workzone.getByRole("button",{name:"묶기 기준",exact:true}).click();assert.deepEqual(await state(),saved);assert.equal(await page.locator("#group-scope").inputValue(),subject("group","api"));
 });
 await check("subset stack, surface zoom and transfer are explicit UI actions",async()=>{
  await reset();await page.locator(".layout-actions").evaluate(e=>e.open=true);
  await page.locator("#stack-tabs").selectOption(["a","b"]);await page.locator("#stack-apply").click();assert.equal(Object.keys((await frame()).placements).length,3);
  const recipe=(await state()).views.main;await page.locator("#zoom").click();assert.equal(Object.keys((await frame()).placements).length,1);assert.deepEqual((await state()).views.main,recipe);
  await page.locator("#zoom-reset").click();assert.equal(Object.keys((await frame()).placements).length,3);
  await page.locator("#transfer-view").selectOption("project");await page.locator("#transfer").click();assert.equal((await state()).surface.active_view,"project");assert((await state()).views.main.hidden.includes("a"));await uniqueDisplay();
 });
 await check("six nested ancestors keep the selected body; one row keeps only its own name",async()=>{
  await reset();const commands=[];for(let i=0;i<6;i++)commands.push({op:"group.create",id:`n${i}`,name:`단계 ${i} 界`});
  for(let i=0;i<5;i++)commands.push({op:"group.add",group:`n${i}`,member:{kind:"group",id:`n${i+1}`}});
  commands.push({op:"group.add",group:"n5",member:{kind:"tab",id:"a"}},{op:"view.scope",view:"main",scope:{kind:"group",id:"n0"}});await raw(commands);const before=await state();
  for(const rows of [16,15,8]){await page.locator("#rows").fill(String(rows));await page.locator("#rows").dispatchEvent("change");const f=await frame();assert(f.placements.a.body.rows>0);assert(f.omitted_contexts.length>0);assert.deepEqual(await state(),before);await uniqueDisplay();}
  await page.locator("#rows").fill("1");await page.locator("#rows").dispatchEvent("change");assert.deepEqual((await frame()).placements,{});assert.equal((await frame()).input_target,null);assert.equal(await page.locator("#canvas .identity .name").textContent(),before.tabs.a.title);
  await page.locator("#rows").fill("0");await page.locator("#rows").dispatchEvent("change");assert.deepEqual((await frame()).placements,{});assert.equal(await page.locator("#canvas .identity").count(),0);assert.deepEqual(await state(),before);
 });
 await check("v2 import reports semantic normalization with original resources retained",async()=>{
  await reset();const legacy=path.resolve(__dirname,"../crates/model-core/tests/fixtures/v2-cross-scope.json"),original=JSON.parse(fs.readFileSync(legacy));
  await page.locator("#import").setInputFiles(legacy);await page.waitForFunction(()=>document.getElementById("migration-json").textContent.length>0);
  const report=JSON.parse(await page.locator("#migration-json").textContent());assert.equal(report.from_schema,2);assert.equal(report.to_schema,3);assert(report.normalized_scopes.length>0);assert.deepEqual((await state()).tabs,original.tabs);assert.deepEqual((await state()).groups,original.groups);await uniqueDisplay();
 });
 await check("raw duplicate layouts and unknown commands are outside valid model state",async()=>{
  await reset();const before=await state();
  await raw({op:"layout.set",view:"main",layout:{kind:"split",axis:"horizontal",ratio_millis:500,first:{kind:"tab",tab:"a"},second:{kind:"tab",tab:"a"}}});
  assert.deepEqual(await state(),before);assert.match(await page.locator("#status").textContent(),/duplicate_placement/);
  await raw({op:"native.create"});assert.deepEqual(await state(),before);await uniqueDisplay();
 });
 await check("browser snapshot and display roundtrip through the actual native CLI",async()=>{
  await reset();await page.locator("#active-view").selectOption("project");const expected=await state(),expectedFrame=await frame();
  const pending=page.waitForEvent("download");await page.locator("#export").click();const download=await pending;
  const exported=path.join(output,"browser-export.json"),imported=path.join(output,"cli-model.json");await download.saveAs(exported);assert.deepEqual(JSON.parse(fs.readFileSync(exported)),expected);
  function cliRun(args,name){const r=spawnSync(cli,[...args,"--json"],{encoding:"utf8"});fs.writeFileSync(path.join(output,name+".stdout"),r.stdout);fs.writeFileSync(path.join(output,name+".stderr"),r.stderr);assert.equal(r.status,0,r.stderr+r.stdout);return JSON.parse(r.stdout).answer;}
  cliRun(["--state",imported,"state","import","--from",exported],"cli-import");assert.deepEqual(JSON.parse(fs.readFileSync(imported)),expected);
  const fromCli=cliRun(["--state",imported,"display","--cols",String(expectedFrame.canvas.cols),"--rows",String(expectedFrame.canvas.rows)],"cli-display");assert.deepEqual(fromCli,expectedFrame);
  await reset();await page.locator("#import").setInputFiles(exported);await page.waitForFunction(()=>JSON.parse(document.getElementById("state-json").textContent ).surface.active_view==="project");assert.deepEqual(await state(),expected);
 });
 await check("guide runs through scoped rules, placement, narrow and hide/show",async()=>{
  await page.locator("#guide-reset").click();for(let i=0;i<8;i++){await page.locator("#next").click();await uniqueDisplay();}
  assert(await page.locator("#next").isDisabled());assert.deepEqual((await state()).tabs,initial.tabs);
  await page.screenshot({path:path.join(output,"desktop-guide-end.png"),fullPage:true});
 });
 await check("safe text, mobile viewport and no external requests",async()=>{
  await reset();await raw({op:"tab.rename",id:"a",title:'<img src=x onerror="window.injected=true">'});assert.equal(await page.locator("img").count(),0);assert.equal(await page.evaluate(()=>window.injected),undefined);
  await reset();await page.setViewportSize({width:390,height:844});await page.waitForFunction(()=>JSON.parse(document.getElementById("frame-json").textContent).canvas.cols<50);await uniqueDisplay();
  assert(await page.evaluate(()=>document.documentElement.scrollWidth<=innerWidth));await page.screenshot({path:path.join(output,"mobile.png"),fullPage:true});
  assert.deepEqual(report.errors,[]);assert.deepEqual(report.requests,[]);
 });
 await check("opaque IDs cannot inherit a JavaScript prototype placement",async()=>{
  await page.setViewportSize({width:1440,height:1100});await reset();
  await raw([{op:"tab.register",id:"constructor",workspace:"mac",title:"Opaque ID",kind:"terminal"},{op:"group.add",group:"api",member:{kind:"tab",id:"constructor"}},{op:"view.focus",view:"main",tab:"constructor"}]);
  await page.locator("#rows").fill("6");await page.locator("#rows").dispatchEvent("change");await page.locator("#narrow").click();
  await uniqueDisplay();assert.deepEqual(report.errors,[]);
 });
 report.ok=true;
})().catch(error=>{report.ok=false;report.failure=error.stack;process.exitCode=1;}).finally(async()=>{if(browser)await browser.close();report.finished=new Date().toISOString();fs.writeFileSync(path.join(output,"result.json"),JSON.stringify(report,null,2)+"\n");console.log(JSON.stringify({ok:report.ok,passed:report.scenarios.length,failure:report.failure,result:path.join(output,"result.json")}));});
