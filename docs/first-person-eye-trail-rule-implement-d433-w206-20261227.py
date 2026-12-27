"""Offline model of the reference first-person eye trail. Run from the repository root.
Input: the stored reference stair and curb samples in kuluu-render-world/src/camera.rs."""
import math
def run(v,fps,T=4,rel=2.0,delay=0):
    n=60//fps;p=a=0.;e=-.5;P=[0.];o=[]
    for i in range(int(T*fps)):
        if i<rel*fps: p+=v/fps
        P.append(p); t=P[max(0,len(P)-1-delay)]
        for _ in range(n): a+=(t-a)/8
        if abs(a-.5-e)>.01:
            for _ in range(n): e+=(a-.5-e)/8
        o.append(p-e)
    return o
for v in (5,2.5):
  for fps in (30,60):
    for d in (0,fps//30):
      o=run(v,fps,delay=d);r=int(2*fps)
      print(v,fps,'delay',d,'steady',round(o[r-1],3),'start@.1,.2,.3,.5,1.0s',[round(o[int(t*fps)-1],3) for t in(.1,.2,.3,.5,1.)],'rel@.1,.2,.3,.5,.8,1.2',[round(o[r+int(t*fps)-1],3) for t in(.1,.2,.3,.5,.8,1.2)])
# stair fit with dead band
import re
s=open('kuluu-render-world/src/camera.rs').read()
def arr(n):
    m=re.search(r'const '+n+r': \[f32; \d+\] = \[(.*?)\];',s,re.S); return [float(x) for x in re.findall(r'-?\d+\.\d+',m[1])]
F=arr('STAIR_FEET_REFERENCE');E=arr('STAIR_EYE_REFERENCE');C=arr('CURB_EYE_REFERENCE')
B=[0,.4183]+[.5]*(len(C)-2)
def s2(b):
    a=e=b[0];o=[]
    for i in range(len(b)):
        t=b[max(0,i-1)]
        for _ in 1,1:a+=(t-a)/8
        if abs(a-e)>.01:
            for _ in 1,1:e+=(a-e)/8
        o.append(e)
    return o
for nm,b,r in(('stair',F,E),('curb',B,C)):
    x=[p-q for p,q in zip(s2(b),r)];print(nm,round(max(map(abs,x)),4))
