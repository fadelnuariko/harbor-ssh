async function exercise() {
 await invoke('trace',{line:'test started'})
 const [port,pin,stage,url,email,secret] = await invoke<string[]>('fixture')
 const wait = async (test:()=>boolean,label:string) => {
   await invoke('trace',{line:label})
   for(let i=0;i<150;i++){ if(test())return;await new Promise(r=>setTimeout(r,40)) }
   throw Error(label+' '+$('#status').textContent+' '+$('#vault [role=alert]').textContent+' '+$('#editor [role=alert]').textContent)
 }
 const pointer=(type:string,x:number,y:number,target:EventTarget=window,buttons=1)=>target.dispatchEvent(new PointerEvent(type,{bubbles:true,button:0,buttons,clientX:x,clientY:y,pointerType:'mouse'}))
 const dragTo=async(row:string,target:()=>HTMLElement|null)=>{
   const from=$(row).getBoundingClientRect();pointer('pointerdown',from.x+20,from.y+10,$(row))
   pointer('pointermove',from.x+22,from.y+12);if(document.querySelector('.ghost'))throw Error('drag started by a small movement')
   pointer('pointermove',from.x+40,from.y+30)
   await wait(()=>!!document.querySelector('.ghost')&&!!document.querySelector('#hosts .row.moving')&&!!target(),'drag started')
   const to=target()!.getBoundingClientRect();pointer('pointermove',to.x+20,to.y+10)
   if(!target()!.classList.contains('over'))throw Error('drop target not marked')
   pointer('pointerup',to.x+20,to.y+10,window,0)
   if(document.querySelector('.ghost'))throw Error('drag not finished')
   // The click a real mouse sends after the release must not connect.
   const before=tabs.size;$(row+' button').click();if(tabs.size!==before)throw Error('drop opened a terminal')
 }
 const menu=(id:string)=>[...document.querySelectorAll<HTMLElement>(`#${id}Menu:not([hidden]) [role=option]`)]
 const choose=(option:HTMLElement)=>option.dispatchEvent(new MouseEvent('mousedown',{bubbles:true,cancelable:true}))
 field('password').value='temporary-native-test';$('#unlock button').click()
 await wait(()=>!vault.open,'unlock')
 if(stage.includes('-')) {
   const has=(selector:string)=>!!document.querySelector(selector)
   $('#signin').click();field('server').value=url;field('email').value=email;field('accountPassword').value=secret;$('#login button.primary').click()
   await wait(()=>!portal.open&&($('#teamNote').textContent?.startsWith('Your device key')??false),'sign in and register device')
   const box=()=>$<HTMLInputElement>('#people input')
   const offerTo=async(expected:boolean)=>{
     $('#hosts .row button:last-child').click();await wait(()=>editor.open&&!$('#shareOpen').hidden,'share button')
     $('#shareOpen').click();await wait(()=>has('#people input:enabled'),'accounts listed')
     if(document.querySelectorAll('#people input').length!==1||!$('#people').textContent?.includes('Device key'))throw Error('account list')
     if(box().checked!==expected)throw Error('unexpected sharing state')
     box().click();$('#share button.primary').click();await wait(()=>!sharing.open,'sharing saved')
   }
   const sent='#hosts .row .name .icon'
   if(stage==='member-join'&&(has('#hosts .row')||!$('#hosts').textContent?.startsWith('No hosts yet')))throw Error('unexpected host list')
   if(stage==='owner-share'){await offerTo(false);await wait(()=>has(sent),'shared-with-others mark')}
   if(stage==='owner-withdraw'){await wait(()=>has(sent),'mark restored after sign-in');await offerTo(true);await wait(()=>!has(sent),'mark removed')}
   if(stage==='member-connect') {
     await wait(()=>has('#hosts .row.shared'),'shared server listed')
     const entry=$<HTMLButtonElement>('#hosts .row.shared button')
     if(document.querySelectorAll('#hosts .row').length!==1||!entry.textContent?.includes('Sandbox')||!entry.title.includes('Shared by Owner'))throw Error('shared row')
     if(!has('#hosts .row.shared .badge [aria-label="Shared with you"]')||has('#hosts .group'))throw Error('shared mark')
     // A received server can be grouped locally but not edited.
     $('#hosts .row.shared button:last-child').click();await wait(()=>details.open&&!editor.open,'details of shared server')
     if(!$('#origin').textContent?.includes('Shared by Owner'))throw Error('origin')
     field('sharedCategory').value='Team';$('#group button.primary').click()
     await wait(()=>!details.open&&$('#hosts .group')?.textContent==='Team1','category on shared server')
     $('#hosts .row.shared button').click()
     await wait(()=>question.open,'trust prompt for shared server');if(!$('#question p').textContent?.includes(pin))throw Error('wrong pin')
     $('#question [value=yes]').click();await wait(()=>active?.state==='Connected','shared connection')
     const text=()=>{const buf=active!.term.buffer.active;return Array.from({length:buf.length},(_,i)=>buf.getLine(i)?.translateToString()).join('')}
     await wait(()=>text().includes('READY'),'shared prompt');await close(active!)
     $('#signout').click();await wait(()=>$('#teamBox').hidden&&!has('#hosts .row')&&!has('#hosts .group'),'sign out clears shared servers')
   }
   if(stage==='member-empty'&&(has('#hosts .row')||!$('#hosts').textContent?.startsWith('No hosts yet')))throw Error('withdrawn server still listed')
   if(stage==='member-offer') {
     // An ordinary member adds a host of its own and shares it.
     $('#add').click()
     for(const [k,v] of Object.entries({host:'127.0.0.1',label:'Member box',username:'demo',secret:'fixture',port}))field(k).value=v
     $('#save button.primary').click();await wait(()=>!editor.open&&has('#hosts .row:not(.shared)'),'member host saved')
     await offerTo(false);await wait(()=>has(sent),'member shared-with-others mark')
   }
   if(stage==='owner-receive') {
     await wait(()=>has('#hosts .row.shared'),'member server listed for owner')
     const names=[...document.querySelectorAll('#hosts .group small')].map(n=>n.textContent).join()
     if(names!=='Lab,Uncategorized')throw Error('groups '+names)
     const rows=[...document.querySelectorAll<HTMLElement>('#hosts .row')].map(r=>r.className+':'+r.querySelector('.name')?.textContent).join()
     if(rows!=='row:Sandbox,row shared:Member box')throw Error('merged list '+rows)
     if(!$<HTMLButtonElement>('#hosts .row.shared button').title.includes('Shared by Member'))throw Error('sender')
     // A received server is dragged into a category, then taken out again with the category select.
     const labels=()=>[...document.querySelectorAll('#hosts .group')].map(n=>n.textContent).join()
     await dragTo('#hosts .row.shared',()=>document.querySelector<HTMLElement>('#hosts .section[data-category="Lab"]'))
     await wait(()=>labels()==='Lab2'&&has('#hosts .row.shared'),'shared server dropped on a category')
     $('#hosts .row.shared button:last-child').click();await wait(()=>details.open,'details after drop')
     if(field('sharedCategory').value!=='Lab')throw Error('category after drop')
     field('sharedCategory').dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}))
     if(menu('sharedCategory').map(o=>o.textContent+':'+o.ariaSelected).join()!=='No category:false,Lab:true')throw Error('category select '+menu('sharedCategory').map(o=>o.textContent+':'+o.ariaSelected).join())
     choose(menu('sharedCategory')[0]);if(field('sharedCategory').value!==''||menu('sharedCategory').length)throw Error('select no category')
     $('#group button.primary').click();await wait(()=>!details.open&&labels()==='Lab1,Uncategorized1','category removed with the select')
     field('search').value='lab';render()
     if(document.querySelectorAll('#hosts .row').length!==1||has('#hosts .row.shared'))throw Error('category search')
   }
   return
 }
 if(stage==='first') {
   $('#add').click()
   for(const [k,v] of Object.entries({host:'127.0.0.1',label:'Sandbox',username:'demo',secret:'fixture',port,category:'Lab'}))field(k).value=v
   const [wide,narrow,choice]=[field('host'),field('port'),$('#kind')].map(n=>n.getBoundingClientRect())
   if(narrow.width<90||Math.abs(choice.height-field('username').getBoundingClientRect().height)>0.5||Math.abs(wide.height-narrow.height)>0.5)throw Error(`form layout ${narrow.width} ${choice.height}`)
   $('#save button.primary').click();await wait(()=>!editor.open,'save')
 }
 if(stage==='first') {
   $('#hosts .row button:last-child').click();await wait(()=>editor.open,'editor')
   if(field('category').value!=='Lab'||!$('#shareOpen').hidden)throw Error('editor state')
   field('secret').value='deliberately incorrect';$('#save button.primary').click();await wait(()=>!editor.open,'edit')
 }
 // The category is kept in the vault across edits and restarts, and its group folds.
 const head=()=>$<HTMLButtonElement>('#hosts .group')
 if(head()?.textContent!=='Lab1'||!document.querySelector('#hosts .row .badge [aria-label="Your host"]'))throw Error('category header')
 head().click();if(document.querySelector('#hosts .row')||head().ariaExpanded!=='false')throw Error('fold')
 head().click();if(!document.querySelector('#hosts .row'))throw Error('unfold')
 if(stage==='first') {
   // Dragging the host out of its only category removes the headers; typing a new name in the editor creates the category again.
   await dragTo('#hosts .row',()=>document.querySelector<HTMLElement>('#hosts .section[data-category=""]'))
   await wait(()=>!document.querySelector('#hosts .group')&&!!document.querySelector('#hosts .row'),'host dragged out of its category')
   $('#hosts .row button:last-child').click();await wait(()=>editor.open,'editor after drag')
   const input=field('category');if(input.value!=='')throw Error('category kept after drag')
   input.dispatchEvent(new PointerEvent('pointerdown',{bubbles:true}))
   if(menu('category').map(o=>o.textContent).join()!=='No category')throw Error('empty category select')
   input.value='Lab';input.dispatchEvent(new Event('input',{bubbles:true}))
   if(menu('category').map(o=>o.textContent).join()!=='Create “Lab”')throw Error('create option '+menu('category').map(o=>o.textContent).join())
   const list=$('#categoryMenu').getBoundingClientRect(),box=input.getBoundingClientRect()
   if(Math.abs(list.left-box.left)>1||Math.abs(list.width-box.width)>1||(list.top<box.bottom&&list.bottom>box.top)||list.top<0||list.bottom>innerHeight)throw Error('category list position')
   input.dispatchEvent(new KeyboardEvent('keydown',{key:'ArrowDown',bubbles:true,cancelable:true}))
   input.dispatchEvent(new KeyboardEvent('keydown',{key:'Enter',bubbles:true,cancelable:true}))
   if(input.value!=='Lab'||menu('category').length||!editor.open)throw Error('keyboard choice')
   $('#save button.primary').click();await wait(()=>!editor.open&&head()?.textContent==='Lab1','category created by typing')
 }
 const open=()=>$('#hosts .row button').click()
 const connected=()=>active?.state==='Connected'
 open()
 if(stage==='first'){
   await wait(()=>question.open,'trust prompt');if(!$('#question p').textContent?.includes(pin))throw Error('wrong pin')
   $('#question [value=yes]').click()
   await wait(()=>$('#status').textContent?.includes('Authentication failed')??false,'wrong password')
   await close(active!);$('#hosts .row button:last-child').click();field('secret').value='fixture';$('#save button.primary').click();await wait(()=>!editor.open,'restore password');open()
 }
 await wait(connected,'connection')
 const sees=(str:string)=>{const buf=active!.term.buffer.active;return Array.from({length:buf.length},(_,i)=>buf.getLine(i)?.translateToString()).join('').includes(str)}
 await wait(()=>sees('READY'),'prompt')
 active!.term.input('probe\r',true);await wait(()=>sees('ANSWER ✓'),'terminal echo')
 active!.term.resize(70,20);await wait(()=>sees('SIZE:70x20'),'resize')
 open();await wait(()=>tabs.size===2&&connected(),'two tabs')
 await invoke('trace',{line:'two-tab sample'})
 await new Promise(r=>setTimeout(r,500))
 active!.term.input('exit\r',true);await wait(()=>active?.state==='Closed','remote exit')
 $('#reconnect')?.click();await wait(connected,'reconnect')
 $('#disconnect').click();await wait(()=>active?.state==='Closed','disconnect')
 await close(active!);await wait(connected,'first tab still connected');await close(active!)
}
void exercise().then(()=>invoke('outcome',{result:'PASS'})).catch(e=>invoke('outcome',{result:String(e)}))
