import{h as b,d as N,u as T,c as d,a as e,i,j as t,k as I,n as L,R as V,F as v,l as M,t as m,m as R,p as A,g as B,q as z,f as H,o as u,b as S,s as j}from"./index-BixFWx9y.js";/**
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
 */const $=({size:n,strokeWidth:s=2,absoluteStrokeWidth:a,color:c,iconNode:g,name:x,class:k,...f},{slots:l})=>b("svg",{...h,width:n||h.width,height:n||h.height,stroke:c||h.stroke,"stroke-width":a?Number(s)*24/Number(n):s,class:["lucide",`lucide-${q(x??"icon")}`],...f},[...g.map(o=>b(...o)),...l.default?[l.default()]:[]]);/**
 * @license lucide-vue-next v0.469.0 - ISC
 *
 * This source code is licensed under the ISC license.
 * See the LICENSE file in the root directory of this source tree.
 */const y=(n,s)=>(a,{slots:c})=>b($,{...a,iconNode:s,name:n},c);/**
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
 */const E=y("SettingsIcon",[["path",{d:"M12.22 2h-.44a2 2 0 0 0-2 2v.18a2 2 0 0 1-1 1.73l-.43.25a2 2 0 0 1-2 0l-.15-.08a2 2 0 0 0-2.73.73l-.22.38a2 2 0 0 0 .73 2.73l.15.1a2 2 0 0 1 1 1.72v.51a2 2 0 0 1-1 1.74l-.15.09a2 2 0 0 0-.73 2.73l.22.38a2 2 0 0 0 2.73.73l.15-.08a2 2 0 0 1 2 0l.43.25a2 2 0 0 1 1 1.73V20a2 2 0 0 0 2 2h.44a2 2 0 0 0 2-2v-.18a2 2 0 0 1 1-1.73l.43-.25a2 2 0 0 1 2 0l.15.08a2 2 0 0 0 2.73-.73l.22-.39a2 2 0 0 0-.73-2.73l-.15-.08a2 2 0 0 1-1-1.74v-.5a2 2 0 0 1 1-1.74l.15-.09a2 2 0 0 0 .73-2.73l-.22-.38a2 2 0 0 0-2.73-.73l-.15.08a2 2 0 0 1-2 0l-.43-.25a2 2 0 0 1-1-1.73V4a2 2 0 0 0-2-2z",key:"1qme2f"}],["circle",{cx:"12",cy:"12",r:"3",key:"1v7zrd"}]]),K={class:"flex min-h-screen bg-background text-foreground"},Z={class:"flex w-56 shrink-0 flex-col border-r bg-card"},G={class:"flex h-14 items-center gap-2 border-b px-4 font-semibold"},J={class:"flex-1 space-y-1 overflow-y-auto p-2"},P={key:0,class:"px-3 pt-3 pb-1 text-xs font-medium text-muted-foreground"},Q={class:"border-t p-3 text-sm"},U={class:"truncate font-medium"},X={class:"truncate text-xs text-muted-foreground"},Y={class:"min-w-0 flex-1"},W={class:"flex h-14 items-center border-b px-6 text-sm text-muted-foreground"},ee={class:"p-6"},se=N({__name:"MainLayout",setup(n){const s=T(),a=B(),c=H(),g=[{id:"sys",parentId:null,name:"系统管理",menuType:"M",path:null,component:null,permission:null,icon:null,sort:0,visible:1,status:1,children:[{id:"sys-user",parentId:"sys",name:"用户管理",menuType:"C",path:"/system/user",component:null,permission:"system:user:list",icon:null,sort:1,visible:1,status:1,children:[]},{id:"sys-role",parentId:"sys",name:"角色管理",menuType:"C",path:"/system/role",component:null,permission:"system:role:list",icon:null,sort:2,visible:1,status:1,children:[]},{id:"sys-menu",parentId:"sys",name:"菜单管理",menuType:"C",path:"/system/menu",component:null,permission:"system:menu:list",icon:null,sort:3,visible:1,status:1,children:[]},{id:"sys-group",parentId:"sys",name:"组管理",menuType:"C",path:"/system/group",component:null,permission:"system:group:list",icon:null,sort:4,visible:1,status:1,children:[]}]}],x=z(()=>s.menus.length>0?s.menus:g);function k(l){return l!==null&&a.path===l}async function f(){await s.logout(),c.push({name:"login"})}return(l,o)=>{var _,w,C;return u(),d("div",K,[e("aside",Z,[e("div",G,[i(t(E),{class:"h-5 w-5"}),o[0]||(o[0]=e("span",null,"demo 管理后台",-1))]),e("nav",J,[i(t(V),{to:"/",class:L(["flex items-center gap-2 rounded-md px-3 py-2 text-sm hover:bg-accent",{"bg-accent font-medium":t(a).path==="/"}])},{default:I(()=>[i(t(O),{class:"h-4 w-4"}),o[1]||(o[1]=R(" 首页 ",-1))]),_:1},8,["class"]),(u(!0),d(v,null,M(x.value,r=>(u(),d(v,{key:r.id},[r.children.length?(u(),d("div",P,m(r.name),1)):S("",!0),(u(!0),d(v,null,M(r.children.length?r.children:[r],p=>(u(),j(t(V),{key:p.id,to:p.path??"/",class:L(["flex items-center justify-between rounded-md px-3 py-2 text-sm hover:bg-accent",{"bg-accent font-medium":k(p.path)}])},{default:I(()=>[e("span",null,m(p.name),1),i(t(F),{class:"h-3.5 w-3.5 text-muted-foreground"})]),_:2},1032,["to","class"]))),128))],64))),128))]),e("div",Q,[e("div",U,m(((_=t(s).user)==null?void 0:_.nickname)||((w=t(s).user)==null?void 0:w.username)),1),e("div",X,m((C=t(s).user)==null?void 0:C.username),1),e("button",{class:"mt-2 flex items-center gap-1.5 rounded-md px-2 py-1 text-xs text-muted-foreground hover:bg-accent hover:text-foreground",onClick:f},[i(t(D),{class:"h-3.5 w-3.5"}),o[2]||(o[2]=R(" 退出登录 ",-1))])])]),e("main",Y,[e("header",W,m(t(a).meta.title??"管理后台"),1),e("div",ee,[i(t(A))])])])}}});export{se as default};
