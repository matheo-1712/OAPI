const { test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const vm = require('node:vm');
const clientScript = fs.readFileSync('public/api-client.js','utf8');
function client(fetch) {
    const context = vm.createContext({ fetch, URL, AbortSignal });
    return vm.runInContext(clientScript + '\nOAPI', context);
}
const schema = { paths: {
    '/custom/profiles/me': { post: { operationId: 'create_my_discord_summary' } },
    '/custom/minecraft/{uuid}': { parameters: [{ name:'uuid', in:'path' }], post: { operationId: 'create_minecraft_summary_by_id' } }
} };
test('tools discover configured routes from OpenAPI and encode path parameters', async () => {
    let calls = 0;
    const api = client(async path => { assert.equal(path, '/api-docs/openapi.json'); calls++; return { ok:true, json: async () => schema }; });
    assert.equal(await api.route('create_my_discord_summary'), '/custom/profiles/me');
    assert.equal(await api.route('create_minecraft_summary_by_id', { uuid:'abc/def' }), '/custom/minecraft/abc%2Fdef');
    assert.equal(calls,1);
    await assert.rejects(api.route('missing'), /pas disponible/);
    await assert.rejects(api.route('create_minecraft_summary_by_id'), /Paramètre manquant/);
});
test('HTTP errors distinguish authentication, forbidden access and retry delays', async () => {
    for (const [status, message] of [[401,/session/],[403,/droits/],[429,/17 s/],[503,/503/]]) {
        const api = client(async () => ({ ok:false, status, headers:{ get:()=> '17' } }));
        await assert.rejects(api.request('/api/test'), error => error.status===status && message.test(error.message));
    }
});
test('requests use the session and never follow arbitrary external paths', async () => {
    let calls=0;
    const api=client(async (path, options) => {
        calls++; assert.equal(options.method,'POST'); assert.equal(options.credentials,'same-origin'); assert.equal(options.cache,'no-store');
        return { ok:true, json:async()=>({url:'/generated_images/discord_summary/123/a.png'}) };
    });
    await api.request('/api/card','POST');
    for(const url of ['https://external.test','//external.test','/unresolved/{id}','/\\external.test']) await assert.rejects(api.request(url), /invalide/);
    assert.equal(calls,1);
});
test('failed catalogue loading can be retried', async () => {
    let calls=0;
    const api=client(async () => { if(calls++===0) throw new Error('offline'); return { ok:true,json:async()=>schema }; });
    await assert.rejects(api.spec(), /joindre/);
    assert.equal((await api.spec()).paths,schema.paths);
});
test('generated image previews are restricted to same-origin protected images', () => {
    const api=client(()=>{}), origin='https://oapi.example';
    assert.equal(api.imageURL('/generated_images/discord_summary/123/a.png',origin), origin+'/generated_images/discord_summary/123/a.png');
    for(const value of ['javascript:alert(1)','https://external.test/a.png','/api/auth/logout','//external.test/generated_images/a.png']) assert.throws(()=>api.imageURL(value,origin), /invalide/);
});
function tools(generateError, accounts, latest = null) {
    const nodes = new Map(), requests=[], sessions=[];
    const element = () => ({ hidden:false,disabled:false,textContent:'',value:'',children:[],events:{},addEventListener(name,fn){this.events[name]=fn;},append(...items){this.children.push(...items);},replaceChildren(...items){this.children=items;},setAttribute(){},removeAttribute(){} });
    const get=id=>{ if(!nodes.has(id)) nodes.set(id,element()); return nodes.get(id); };
    for(const kind of ['discord','retrospective','minecraft','trainer']) get(kind+'-result').children=['example'];
    const context=vm.createContext({ Intl, document:{getElementById:get,createElement:element}, location:{origin:'https://oapi.example'}, showSession:value=>sessions.push(value),
        OAPI:{ route:async name=>'/'+name, imageURL:value=>'https://oapi.example'+value,
            request:async (path,method)=>{ requests.push({path,method}); if(path==='/my_accounts'&&accounts) return accounts; if(method!=='POST') return latest; if(generateError) throw generateError; return {url:'/generated_images/a.png',generated_at:'2026-12-30T10:00:00Z'}; } }
    });
    vm.runInContext(fs.readFileSync('public/tools.js','utf8'), context);
    return {get,requests,sessions,context};
}
test('the connected user card is generated and replaces the example', async () => {
    const member=tools();
    await member.get('discord-generate').events.click();
    assert.equal(member.requests.at(-1).method,'POST');
    assert.equal(member.requests.at(-1).path,'/create_my_discord_summary');
    assert.equal(member.get('discord-result').children[0].alt,'Carte de profil Discord');
    assert.equal(member.get('discord-generate').disabled,false);
});
test('the retrospective has its own card and explains a year without activity', async () => {
    const member=tools();
    await member.get('retrospective-generate').events.click();
    assert.equal(member.requests.at(-1).path,'/create_my_retrospective');
    assert.equal(member.get('retrospective-result').children[0].alt,'Rétrospective Antre des Loutres 2026');
    assert.deepEqual(member.get('discord-result').children,['example']);
    const without=tools(Object.assign(new Error('HTTP 404'),{status:404}));
    await without.get('retrospective-generate').events.click();
    assert.match(without.get('retrospective-status').textContent,/Rien d’enregistré pour vous en 2026/);
});
test('expired sessions bring the visitor page back', async () => {
    const member=tools(Object.assign(new Error('Session expirée'),{status:401}));
    await member.get('discord-generate').events.click();
    assert.equal(member.sessions.at(-1).authenticated,false);
});
test('linked Minecraft accounts replace the UUID field and examples survive failures', async () => {
    const accounts=[{uuid:'123456781234123412341234567890ab',playername:'Loutre'}];
    const member=tools(null,accounts);
    await member.context.loadMinecraftAccounts(false);
    const select=member.get('minecraft-account');
    assert.equal(select.children[0].textContent,'Loutre');
    assert.equal(member.get('minecraft-choice').hidden,false);
    select.value=accounts[0].uuid;
    member.get('minecraft-form').events.submit({preventDefault(){}});
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(member.requests.at(-1).method,'POST');
    assert.equal(member.get('minecraft-result').children[0].alt,'Carte de profil Minecraft');
    const failing=tools(new Error('indisponible'),accounts);
    await failing.get('discord-generate').events.click();
    assert.deepEqual(failing.get('discord-result').children,['example']);
    assert.match(failing.get('discord-status').textContent,/indisponible/);
});
test('cards already generated are shown with their date instead of the example', async () => {
    const card=name=>({url:'/generated_images/'+name+'.png',generated_at:'2026-12-24T12:00:00Z'});
    const list=[{uuid:'1'.repeat(32),playername:'Loutre',card:card('mc')},{uuid:'2'.repeat(32),playername:'Petite',card:null}];
    const member=tools(null,list,card('discord'));
    member.get('minecraft-account').value=list[0].uuid;
    await member.context.openCards(false);
    assert.equal(member.requests.some(request=>request.method==='POST'),false);
    for(const [kind,name] of [['discord','discord'],['minecraft','mc']]) {
        const [image,date]=member.get(kind+'-result').children;
        assert.equal(image.src,'https://oapi.example/generated_images/'+name+'.png');
        assert.match(date.textContent,/Générée le 24 décembre 2026/);
        assert.equal(member.get(kind+'-generate').textContent,'Actualiser ma carte');
    }
    const select=member.get('minecraft-account');
    select.value=list[1].uuid; select.events.change();
    assert.deepEqual([...member.get('minecraft-result').children],['example']);
    assert.equal(member.get('minecraft-generate').textContent,'Générer ma carte');
    // A card generated now is still there after switching accounts back and forth.
    member.get('minecraft-form').events.submit({preventDefault(){}});
    await new Promise(resolve=>setImmediate(resolve));
    select.value=list[0].uuid; select.events.change();
    select.value=list[1].uuid; select.events.change();
    assert.match(member.get('minecraft-result').children[1].textContent,/30 décembre 2026/);
});
test('trainer cards have their own account, card and message without Cobblemon data', async () => {
    const uuid='1'.repeat(32);
    const list=()=>[{uuid,playername:'Loutre',card:null,trainer_card:{url:'/generated_images/trainer.png',generated_at:'2026-12-24T12:00:00Z'}}];
    const open=async error=>{
        const member=tools(error,list());
        for(const kind of ['minecraft','trainer']) member.get(kind+'-account').value=uuid;
        await member.context.openCards(false);
        return member;
    };
    const member=await open(null);
    assert.deepEqual([...member.get('minecraft-result').children],['example']);
    assert.equal(member.get('trainer-result').children[0].alt,'Carte de dresseur Cobblemon');
    member.get('trainer-form').events.submit({preventDefault(){}});
    await new Promise(resolve=>setImmediate(resolve));
    assert.equal(member.requests.at(-1).path,'/create_trainer_card');
    assert.match(member.get('trainer-result').children[1].textContent,/30 décembre 2026/);
    assert.deepEqual([...member.get('minecraft-result').children],['example']);
    const without=await open(Object.assign(new Error('HTTP 404'),{status:404}));
    without.get('trainer-form').events.submit({preventDefault(){}});
    await new Promise(resolve=>setImmediate(resolve));
    assert.match(without.get('trainer-status').textContent,/données Cobblemon/);
});
test('members without a card keep the example', async () => {
    const member=tools(null,[]);
    await member.context.openCards(false);
    assert.deepEqual([...member.get('discord-result').children],['example']);
});
test('members without a linked Minecraft account get an explanation instead of a form', async () => {
    const member=tools(null,[]);
    await member.context.loadMinecraftAccounts(false);
    assert.match(member.get('minecraft-status').textContent,/Aucun compte Minecraft/);
    assert.equal(member.get('minecraft-generate').hidden,true);
    assert.equal(member.get('minecraft-manual').hidden,true);
});
test('invalid Minecraft IDs never issue generation requests', async () => {
    const member=tools();
    member.get('minecraft-uuid').value='invalid';
    member.get('minecraft-form').events.submit({preventDefault(){}});
    assert.equal(member.requests.some(request => request.method === 'POST'),false);
    assert.match(member.get('minecraft-status').textContent,/UUID Minecraft valide/);
});

test('API catalogue filters routes and never offers OAuth logout as a read action', async () => {
    const elements = new Map();
    const create = tag => ({ tag, textContent:'',value:'',children:[],events:{},addEventListener(name,fn){this.events[name]=fn;},append(...children){this.children.push(...children);},replaceChildren(){this.children=[];},setAttribute(){} });
    const get=id=>{if(!elements.has(id))elements.set(id,create('div'));return elements.get(id);};
    const entries=[
        {path:'/api/auth/logout',method:'get',operationId:'logout',parameters:[],responses:{}},
        {path:'/api/discord/stats/me',method:'get',operationId:'personal',summary:'<img onerror=alert(1)>',tags:['Discord'],parameters:[],responses:{200:{description:'OK'}}},
        {path:'/api/discord-summary/me',method:'post',operationId:'create_my_discord_summary',parameters:[],responses:{}}
    ];
    const context=vm.createContext({document:{getElementById:get,createElement:create}, OAPI:{spec:async()=>({}),entries:()=>entries, request:async()=>({messages:5})}});
    vm.runInContext(fs.readFileSync('public/explorer.js','utf8'),context);
    await new Promise(resolve=>setImmediate(resolve));
    const rows=get('endpoint-list').children;
    assert.equal(rows.length,3);
    assert.equal(rows[0].children.some(child=>child.tag==='button'),false);
    assert.equal(rows[2].children.some(child=>child.tag==='button'),false);
    assert.equal(rows[1].children.find(child=>child.tag==='h3').textContent,'<img onerror=alert(1)>');
    await rows[1].children.find(child=>child.tag==='button').events.click();
    assert.match(rows[1].children.at(-1).textContent,/"messages": 5/);
    get('route-search').value='Discord';
    get('route-method').value='GET';
    get('route-search').events.input();
    assert.equal(get('endpoint-list').children.length,1);
    assert.match(get('catalog-status').textContent,/1 route/);
});
