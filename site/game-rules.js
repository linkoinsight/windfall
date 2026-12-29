// The rules of the game Cat and cucumbers, unchanged (github.com/linkoinsight/cat, source/rules.js, MIT),
// and the plans with which its robot player won all six levels (source/plans.json).
// ---------- the rules of the game: a plain state S, moved on by step() ----------
const GY=549, G=2100, JUMP=835, EEK=1000, RUN=310, CS=.72, H=648;
const PLAT={p0:{l:266,r:436,t:425},p1:{l:496,r:673,t:319},p2:{l:733,r:896,t:407}};
const L=[
 {name:'The drawing',hint:'Run with the arrow keys, jump with space. A scared cat jumps higher!',thint:'A scared cat jumps higher!',bg:'#ffffff',w:1152,start:117,
  ground:[[-900,2100]],plats:[['p0',351,425],['p1',584,319],['p2',814,407]],
  cukes:[{k:'sit',x:418,y:GY},{k:'sit',x:824,y:GY},{k:'sit',x:586,y:316}],
  fish:[[340,367],[610,446],[805,352],[580,211]],box:1024,clouds:[[290,155]]},
 {name:'They can roll',hint:'Rolling cucumbers turn round. Wait, then jump.',bg:'#fffdf3',w:2350,start:117,
  ground:[[-900,3300]],plats:[['p0',690,425],['p2',1130,415],['p1',1390,310],['p0',1700,425]],
  cukes:[{k:'roll',x:480,y:GY,a:470,b:880,v:115},{k:'sit',x:1130,y:GY},{k:'sit',x:1390,y:307},{k:'roll',x:1900,y:GY,a:1520,b:1920,v:150}],
  fish:[[690,360],[930,470],[1390,205],[1700,360],[1700,480]],box:2170,clouds:[[420,130],[1000,170],[1600,120]]},
 {name:'Mind the gaps',hint:'If the cat falls off the paper, it loses a heart.',bg:'#f6fbff',w:2850,start:117,
  ground:[[-900,520],[700,1180],[1660,2130],[2320,3700]],
  plats:[['p2',930,420],['p1',1290,490,130,0,5.2],['p0',1890,415]],
  cukes:[{k:'sit',x:930,y:GY},{k:'hop',x:1900,y:GY,p:2.1,h:120},{k:'roll',x:2420,y:GY,a:2420,b:2520,v:60}],
  fish:[[610,395],[930,355],[1420,400],[1890,345],[2225,395]],box:2680,clouds:[[300,150],[900,120],[1500,160]]},
 {name:'Cucumber weather',hint:'Hide under a plank, or run when it is dry.',bg:'#eef3f7',w:2700,start:117,
  ground:[[-900,1330],[1510,3600]],
  plats:[['p0',620,430],['p1',1010,400],['p2',1760,420],['p1',2020,320]],
  cukes:[{k:'rain',x:620,r:190,p:1.9,o:0},{k:'rain',x:1130,r:150,p:1.7,o:.7},{k:'rain',x:1900,r:220,p:1.5,o:.3},{k:'sit',x:2230,y:GY}],
  fish:[[620,490],[1010,335],[1420,400],[1760,480],[2020,255]],box:2510,clouds:[]},
 {name:'Behind you!',hint:'These cucumbers only creep up when the cat looks away.',bg:'#fff1dc',w:2800,start:350,
  ground:[[-900,1560],[1740,3700]],
  plats:[['p0',760,425],['p1',1030,320],['p2',1290,425],['p1',2030,425]],
  cukes:[{k:'sneak',x:80,y:GY,a:-300,b:1480},{k:'sneak',x:1000,y:GY,a:560,b:1480},{k:'sneak',x:1900,y:GY,a:1810,b:2420},{k:'sneak',x:2330,y:GY,a:1810,b:2420}],
  fish:[[760,360],[1030,255],[1290,470],[1650,395],[2030,360]],box:2620,clouds:[[500,140],[1200,120],[1900,160]]},
 {name:'The big one',hint:'RUN! Never mind the fish.',bg:'#ffe6df',w:4700,start:420,big:1,
  ground:[[-1500,1180],[1370,2150],[2380,3150],[3390,5600]],
  plats:[['p0',850,430],['p2',2265,440],['p1',2700,425],['p0',3270,430]],
  cukes:[{k:'sit',x:850,y:GY},{k:'sit',x:1720,y:GY},{k:'sit',x:2700,y:GY},{k:'sit',x:3800,y:GY}],
  fish:[[850,365],[1275,395],[1720,400],[2265,370],[2700,360],[3270,365],[3800,400]],box:4480,clouds:[[700,130],[1500,160],[2300,120],[3100,150]]}
];
function fresh(i){const l=L[i];return{i,t:0,mode:'play',mt:0,hearts:3,fish:l.fish.map(()=>0),drops:[],
  big:l.big?{x:-330,v:0,stun:0}:null,
  cukes:l.cukes.map(c=>({x:c.x,y:c.y||0,d:c.d||1,h:0,mv:0,n:c.o||0})),
  cat:{x:l.start,y:GY,vx:0,vy:0,on:1,p:-1,coy:0,buf:0,held:0,face:1,fear:0,inv:0,stun:0,spin:0,sx:l.start,drop:0,eek:0,look:1}}}
const platX=(p,t)=>p[1]+(p[3]?p[3]*(.5-.5*Math.cos(t*6.2832/p[5]))*2-p[3]:0);
const CUKE=68, CH=46;
function dangers(S,l){const o=[];S.cukes.forEach((c,i)=>{if(l.cukes[i].k!='rain')o.push([c.x,c.y-c.h])});S.drops.forEach(d=>{if(d.land<.3)o.push([d.x,d.y])});return o}
function hurt(S,ev,dir,big){const c=S.cat;if(c.inv>0||S.mode!='play')return;S.hearts--;c.inv=1.9;c.stun=big?.35:.5;c.vy=-860;c.vx=dir*(big?520:270);c.on=0;c.p=-1;c.spin=dir;ev.push('scream');if(S.hearts<=0){S.mode='lost';S.mt=0}}
function step(S,I,dt,ev){const l=L[S.i],c=S.cat;S.t+=dt;S.mt+=dt;if(I.l||I.r||I.j)S.go=S.go||S.t;
 if(S.mode=='win')return;
 // cucumbers
 S.cukes.forEach((q,i)=>{const d=l.cukes[i];q.mv=0;
  if(d.k=='roll'){q.x+=q.d*d.v*dt;if(q.x>d.b){q.x=d.b;q.d=-1}if(q.x<d.a){q.x=d.a;q.d=1}q.mv=1}
  else if(d.k=='hop'){const f=(S.t%d.p)/d.p;const u=f<.4?f/.4:0;const h=4*d.h*u*(1-u);if(q.h==0&&h>0)ev.push('boing');q.h=h;}
  else if(d.k=='sneak'){const s=Math.sign(c.x-q.x),away=s==c.look&&Math.abs(c.x-q.x)<760;
    if(away&&S.go&&S.t>S.go+.5){const nx=q.x+s*165*dt;if(nx>d.a&&nx<d.b){q.x=nx;q.mv=1;q.d=s}}}
  else if(d.k=='rain'){q.x=d.x+Math.sin(S.t*.7+i*2)*d.r;q.y=150;q.n+=dt;if(q.n>d.p){q.n-=d.p;if(Math.abs(q.x-c.x)<900){S.drops.push({x:q.x,y:200,v:60,land:0});ev.push('drip')}}}
 });
 S.drops=S.drops.filter(d=>{if(d.land){d.land+=dt;return d.land<.6}
  const o=d.y;d.v=Math.min(430,d.v+900*dt);d.y+=d.v*dt;let f=1e9;
  for(const p of l.plats){const P=PLAT[p[0]],w=(P.r-P.l)/2,x=platX(p,S.t);if(Math.abs(d.x-x)<w+30&&o<=p[2]&&d.y>=p[2])f=p[2]}
  if(d.y>=GY&&l.ground.some(g=>d.x>g[0]&&d.x<g[1]))f=Math.min(f,GY);
  if(f<1e9){d.y=f;d.land=.001;ev.push('splat')}return d.y<800});
 // fear
 let near=1e9,look=0;for(const[x,y]of dangers(S,l)){const dx=Math.max(0,Math.abs(c.x-x)-CUKE-20),dy=Math.max(0,Math.max((y-CH)-c.y,(c.y-88)-y));const d=Math.hypot(dx,dy);if(d<near){near=d;look=Math.sign(x-c.x)}}
 if(S.big&&S.go){const d=c.x-S.big.x-20;if(d<near){near=Math.max(0,d-120);look=-1}}
 const scared=near<135;c.fear+=((scared?1:0)-c.fear)*Math.min(1,dt*(scared?16:4));c.fl=look;
 // the cat
 const lost=S.mode=='lost';
 c.inv=Math.max(0,c.inv-dt);c.stun=Math.max(0,c.stun-dt);c.drop=Math.max(0,c.drop-dt);
 let ax=lost?0:(I.r?1:0)-(I.l?1:0);
 if(c.stun>0)ax=0;else c.spin=0;
 if(ax){c.face=ax;c.look=ax}
 const want=ax*RUN,ac=c.stun>0?0:(c.on?(ax?2600:3000):(ax?2100:900));
 if(c.vx<want)c.vx=Math.min(want,c.vx+ac*dt);else c.vx=Math.max(want,c.vx-ac*dt);
 if(I.j&&!c.held)c.buf=.13;c.held=I.j;c.buf=Math.max(0,c.buf-dt);c.coy=c.on?.1:Math.max(0,c.coy-dt);
 if(I.d&&c.on&&c.p>=0){c.drop=.2;c.on=0;c.p=-1;c.coy=0}
 if(c.buf>0&&c.coy>0&&c.stun<=0&&!lost){const e=scared;c.vy=-(e?EEK:JUMP);c.eek=e?1:0;c.on=0;c.p=-1;c.buf=c.coy=0;c.cut=1;ev.push(e?'eek':'jump')}
 if(!I.j&&c.vy<-330&&c.cut&&c.stun<=0){c.vy=-330;c.cut=0}
 if(c.on&&c.p>=0){const p=l.plats[c.p];c.x+=platX(p,S.t)-platX(p,S.t-dt)}
 const oy=c.y,was=c.on;c.vy=Math.min(1000,c.vy+G*dt);c.x+=c.vx*dt;c.y+=c.vy*dt;
 if(c.x<30){c.x=30;c.vx=0}if(c.x>l.w-30)c.x=l.w-30;
 c.on=0;
 if(c.vy>=0&&!(lost&&S.mt>.05)){
  l.plats.forEach((p,i)=>{const P=PLAT[p[0]],w=(P.r-P.l)/2+14;if(c.drop<=0&&oy<=p[2]+6&&c.y>=p[2]&&Math.abs(c.x-platX(p,S.t))<w){c.y=p[2];c.vy=0;c.on=1;c.p=i}});
  if(!c.on&&oy<=GY+14&&c.y>=GY&&l.ground.some(g=>c.x>g[0]-14&&c.x<g[1]+14)){c.y=GY;c.vy=0;c.on=1;c.p=-1;if(!scared&&l.ground.some(g=>c.x>g[0]+50&&c.x<g[1]-50))c.sx=c.x}
 }
 if(c.on&&!was)ev.push('land');
 if(lost)return;
 if(c.y>800){S.hearts--;ev.push('fall');if(S.hearts<=0){S.mode='lost';S.mt=0;return}c.x=c.sx;c.y=GY-150;c.vx=c.vy=0;c.inv=2;c.stun=0;if(S.big){S.big.stun=1.6;S.big.x=Math.min(S.big.x,c.x-420)}}
 for(const[x,y]of dangers(S,l)){const dx=c.x-x;if(Math.abs(dx)<CUKE-10+19&&c.y>y-CH+11&&c.y-84<y-5)hurt(S,ev,dx<0?-1:1)}
 if(S.big){const b=S.big;if(b.stun>0)b.stun-=dt;else if(S.go&&S.t>S.go+.4){const v=(c.x-b.x>560)?345:248;b.v+=(v-b.v)*dt*3;b.x+=b.v*dt}else b.v=0;
  if(b.x>c.x-14&&c.inv<=0){hurt(S,ev,1,1);b.stun=1.3;b.v=0;b.x=c.x-150}}
 l.fish.forEach((f,i)=>{if(!S.fish[i]&&Math.abs(c.x-f[0])<62&&c.y-125<f[1]+14&&c.y>f[1]-16){S.fish[i]=1;ev.push('fish'+i)}});
 const left=S.fish.filter(f=>!f).length;
 if(Math.abs(c.x-l.box)<88&&c.y>420){if(!left||l.big){S.mode='win';S.mt=0;c.wx=c.x;c.wy=c.y;ev.push('win')}else if(!S.ask){S.ask=1;ev.push('ask')}}else S.ask=0;
}

const PLANS=["2224224422112242220","22422244224222244222442222242242222","222442224422424222442024422242222224422244220","22244224224224222442242222224242244222222","2244202422442222242224222442242224442220","22222242222222422222242222222224222222422222222224222222224222222222220"];
