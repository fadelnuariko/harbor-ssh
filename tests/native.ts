async function exercise() {
 await invoke('trace',{line:'test started'})
 const [port,pin,stage] = await invoke<string[]>('fixture')
 const wait = async (test:()=>boolean,label:string) => {
   await invoke('trace',{line:label})
   for(let i=0;i<150;i++){ if(test())return;await new Promise(r=>setTimeout(r,40)) }
   throw Error(label+' '+$('#status').textContent+' '+$('#vault [role=alert]').textContent+' '+$('#editor [role=alert]').textContent)
 }
 field('password').value='temporary-native-test';$('#unlock button').click()
 await wait(()=>!vault.open,'unlock')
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
