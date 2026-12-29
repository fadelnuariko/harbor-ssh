async function exercise() {
 await invoke('trace',{line:'test started'})
 const [port,pin,stage,url,email,secret] = await invoke<string[]>('fixture')
 const wait = async (test:()=>boolean,label:string) => {
   await invoke('trace',{line:label})
   for(let i=0;i<150;i++){ if(test())return;await new Promise(r=>setTimeout(r,40)) }
   throw Error(label+' '+$('#status').textContent+' '+$('#vault [role=alert]').textContent+' '+$('#editor [role=alert]').textContent)
 }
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
   if(stage==='member-join'&&$('#team').textContent!=='Nothing shared with you yet')throw Error('unexpected shared list')
   if(stage==='owner-share')await offerTo(false)
   if(stage==='owner-withdraw')await offerTo(true)
   if(stage==='member-connect') {
     await wait(()=>has('#team .row button'),'shared server listed')
     const entry=$<HTMLButtonElement>('#team .row button')
     if(document.querySelectorAll('#team .row button').length!==1||!entry.textContent?.includes('Sandbox')||!entry.title.includes('Shared by Owner'))throw Error('shared row')
     if(has('#hosts .row'))throw Error('shared server listed as a personal host')
     entry.click()
     await wait(()=>question.open,'trust prompt for shared server');if(!$('#question p').textContent?.includes(pin))throw Error('wrong pin')
     $('#question [value=yes]').click();await wait(()=>active?.state==='Connected','shared connection')
     const text=()=>{const buf=active!.term.buffer.active;return Array.from({length:buf.length},(_,i)=>buf.getLine(i)?.translateToString()).join('')}
     await wait(()=>text().includes('READY'),'shared prompt');await close(active!)
     $('#signout').click();await wait(()=>$('#teamBox').hidden&&!has('#team .row'),'sign out clears shared servers')
   }
   if(stage==='member-empty'&&(has('#team .row')||$('#team').textContent!=='Nothing shared with you yet'))throw Error('withdrawn server still listed')
   return
 }
 if(stage==='first') {
   $('#add').click()
   for(const [k,v] of Object.entries({host:'127.0.0.1',label:'Sandbox',username:'demo',secret:'fixture',port}))field(k).value=v
   $('#save button.primary').click();await wait(()=>!editor.open,'save')
 }
 if(stage==='first') {
   $('#hosts .row button:last-child').click();field('secret').value='deliberately incorrect';$('#save button.primary').click();await wait(()=>!editor.open,'edit')
 }
 const open=()=>$('#hosts button').click()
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
