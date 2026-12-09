import{h as b,d as R,u as N,c as d,a as e,i as r,j as s,k as I,n as T,R as L,F as v,l as V,t as m,m as M,p as A,g as B,q as z,f as H,o as u,b as S,s as j}from"./index-BarNi8nS.js";/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const q=n=>n.replace(/([a-z0-9])([A-Z])/g,"$1-$2").toLowerCase();/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */var h={xmlns:"http://www.w3.org/2000/svg",width:24,height:24,viewBox:"0 0 24 24",fill:"none",stroke:"currentColor","stroke-width":2,"stroke-linecap":"round","stroke-linejoin":"round"};/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const $=({size:n,strokeWidth:t=2,absoluteStrokeWidth:a,color:c,iconNode:g,name:f,class:k,...x},{slots:l})=>b("svg",{...h,width:n||h.width,height:n||h.height,stroke:c||h.stroke,"stroke-width":a?Number(t)*24/Number(n):t,class:["lucide",`lucide-${q(f??"icon")}`],...x},[...g.map(o=>b(...o)),...l.default?[l.default()]:[]]);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const y=(n,t)=>(a,{slots:c})=>b($,{...a,iconNode:t,name:n},c);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const F=y("ChevronRightIcon",[["path",{d:"m9 18 6-6-6-6",key:"mthhwq"}]]);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const O=y("HouseIcon",[["path",{d:"M15 21v-8a1 1 0 0 0-1-1h-4a1 1 0 0 0-1 1v8",key:"5wwlr5"}],["path",{d:"M3 10a2 2 0 0 1 .709-1.528l7-5.999a2 2 0 0 1 2.582 0l7 5.999A2 2 0 0 1 21 10v9a2 2 0 0 1-2 2H5a2 2 0 0 1-2-2z",key:"1d0kgt"}]]);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const D=y("LogOutIcon",[["path",{d:"M9 21H5a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h4",key:"1uf3rs"}],["polyline",{points:"16 17 21 12 16 7",key:"1gabdz"}],["line",{x1:"21",x2:"9",y1:"12",y2:"12",key:"1uyos4"}]]);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const E=y("SettingsIcon",[["path",{d:"M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",key:"1qme2f"}],["circle",{cx:"12",cy:"12",r:"3",key:"1v7zrd"}]]),K={class:"flex min-h-screen bg-background text-foreground"},Z={class:"flex w-56 shrink-0 flex-col border-r bg-card"},G={class:"flex h-14 items-center gap-2 border-b px-4 font-semibold"},J={class:"flex-1 space-y-1 overflow-y-auto p-2"},P={key:0,class:"px-3 pt-3 pb-1 text-xs font-medium text-muted-foreground"},Q={class:"border-t p-3 text-sm"},U={class:"truncate font-medium"},X={class:"truncate text-xs text-muted-foreground"},Y={class:"min-w-0 flex-1"},W={class:"flex h-14 items-center border-b px-6 text-sm text-muted-foreground"},ee={class:"p-6"},te=R({__name:"MainLayout",setup(n){const t=N(),a=B(),c=H(),g=[{id:"sys",parentId:null,name:"系统管理",menuType:"M",path:null,component:null,permission:null,icon:null,sort:0,visible:1,status:1,children:[{id:"sys-user",parentId:"sys",name:"用户管理",menuType:"C",path:"/system/user",component:null,permission:"system:user:list",icon:null,sort:1,visible:1,status:1,children:[]},{id:"sys-role",parentId:"sys",name:"角色管理",menuType:"C",path:"/system/role",component:null,permission:"system:role:list",icon:null,sort:2,visible:1,status:1,children:[]},{id:"sys-menu",parentId:"sys",name:"菜单管理",menuType:"C",path:"/system/menu",component:null,permission:"system:menu:list",icon:null,sort:3,visible:1,status:1,children:[]},{id:"sys-group",parentId:"sys",name:"组管理",menuType:"C",path:"/system/group",component:null,permission:"system:group:list",icon:null,sort:4,visible:1,status:1,children:[]},{id:"sys-dict",parentId:"sys",name:"字典管理",menuType:"C",path:"/system/dict",component:null,permission:"system:dict:list",icon:null,sort:5,visible:1,status:1,children:[]},{id:"sys-config",parentId:"sys",name:"参数管理",menuType:"C",path:"/system/config",component:null,permission:"system:config:list",icon:null,sort:6,visible:1,status:1,children:[]},{id:"sys-log",parentId:"sys",name:"日志管理",menuType:"C",path:"/system/log",component:null,permission:"system:log:list",icon:null,sort:7,visible:1,status:1,children:[]},{id:"sys-online",parentId:"sys",name:"在线用户",menuType:"C",path:"/system/online",component:null,permission:"system:online:list",icon:null,sort:8,visible:1,status:1,children:[]},{id:"sys-data",parentId:"sys",name:"数据管理",menuType:"C",path:"/system/data",component:null,permission:"system:data:list",icon:null,sort:9,visible:1,status:1,children:[]}]}],f=z(()=>t.menus.length>0?t.menus:g);function k(l){return l!==null&&a.path===l}async function x(){await t.logout(),c.push({name:"login"})}return(l,o)=>{var _,w,C;return u(),d("div",K,[e("aside",Z,[e("div",G,[r(s(E),{class:"h-5 w-5"}),o[0]||(o[0]=e("span",null,"demo 管理后台",-1))]),e("nav",J,[r(s(L),{to:"/",class:T(["flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-accent",{"bg-accent font-medium":s(a).path==="/"}])},{default:I(()=>[r(s(O),{class:"h-4 w-4"}),o[1]||(o[1]=M(" 首页 ",-1))]),_:1},8,["class"]),(u(!0),d(v,null,V(f.value,i=>(u(),d(v,{key:i.id},[i.children.length?(u(),d("div",P,m(i.name),1)):S("",!0),(u(!0),d(v,null,V(i.children.length?i.children:[i],p=>(u(),j(s(L),{key:p.id,to:p.path??"/",class:T(["flex items-center justify-between rounded-md px-3 py-2 text-sm hover:bg-accent",{"bg-accent font-medium":k(p.path)}])},{default:I(()=>[e("span",null,m(p.name),1),r(s(F),{class:"h-3.5 w-3.5 text-muted-foreground"})]),_:2},1032,["to","class"]))),128))],64))),128))]),e("div",Q,[e("div",U,m(((_=s(t).user)==null?void 0:_.nickname)||((w=s(t).user)==null?void 0:w.username)),1),e("div",X,m((C=s(t).user)==null?void 0:C.username),1),e("button",{class:"mt-2 flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground",onClick:x},[r(s(D),{class:"h-3.5 w-3.5"}),o[2]||(o[2]=M(" 退出登录 ",-1))])])]),e("main",Y,[e("header",W,m(s(a).meta.title??"管理后台"),1),e("div",ee,[r(s(A))])])])}}});export{te as default};
