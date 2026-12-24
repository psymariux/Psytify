"""The Psytify DJ: a kaki (persimmon) with its calyx, headphones and closed, listening eyes (D-049).

Drawn by this script alone, from signed distance functions: no model, no generated picture, no third-party asset.
Writes design/assets/brand/psytify-dj-{listening,speaking,icon}.png and the Android drawable. About 20 s on 8 cores:

    uv run --no-project --with numpy --with pillow python design/tools/dj.py
"""
import pathlib

import numpy as np
from PIL import Image
from concurrent.futures import ProcessPoolExecutor

def norm(v): return v/np.maximum(np.linalg.norm(v,axis=-1,keepdims=True),1e-9)
def length(*c): return np.sqrt(sum(x*x for x in c))
def smin(a,b,k):
    h=np.clip(.5+.5*(b-a)/k,0,1); return b*(1-h)+a*h-k*h*(1-h)
def ell(p,c,r):
    q=(p-np.array(c)); k0=np.linalg.norm(q/np.array(r),axis=-1); k1=np.linalg.norm(q/np.array(r)**2,axis=-1)
    return k0*(k0-1)/np.maximum(k1,1e-9)

def body(p):
    # a persimmon: wider than tall, a soft four-lobed squareness, a dimple on top
    ang=np.arctan2(p[...,2],p[...,0]); rad=length(p[...,0],p[...,2])
    lobes=.030*np.cos(4*ang+.6)*np.clip(rad,0,1)
    d=ell(p,(0,0,0),(1.0,.85,1.0))-lobes
    return d+.10*np.exp(-(rad/.22)**2)*np.clip(p[...,1],0,1)

def leaves(p):
    ang=np.arctan2(p[...,2],p[...,0])+.16; rad=length(p[...,0],p[...,2])
    reach=.30+.44*np.abs(np.cos(2*ang))**.8
    y=.835-.40*rad**2+.20*np.clip(rad-.40,0,1)
    d=np.maximum(np.abs(p[...,1]-y)-.016, (rad-reach)*.7)
    stem=np.maximum(length(p[...,0]-.02*(p[...,1]-.78),p[...,2])-.05, np.abs(p[...,1]-.88)-.11)
    return smin(d*.6,stem,.05)-.010

def cups(p):
    x=np.abs(p[...,0])
    # ear cups: rounded discs on the sides, tilted a touch forward
    q=np.stack([x-1.06,p[...,1]+.02,p[...,2]-.06],-1)
    r=length(q[...,1],q[...,2])
    outer=length(np.maximum(r-.30,0),np.maximum(np.abs(q[...,0])-.075,0))-.055
    ring=length(r-.23,q[...,0]-.125)-.018
    return outer,ring
def pads(p):
    x=np.abs(p[...,0]); r=length(p[...,1]+.02,p[...,2]-.06)
    return length(r-.27,x-.95)-.095
def band(p):
    # an arch over the head, an ellipse in the xy plane
    q=p.copy(); rad=length(q[...,0]/1.13,(q[...,1]+.02)/1.22)
    d=(rad-1)*1.13
    d=length(np.maximum(np.abs(d)-.035,0),np.maximum(np.abs(q[...,2]-.06)-.085,0))-.03
    return np.maximum(d,-(p[...,1]-.12))
def scene(p):
    o,r=cups(p)
    parts=np.stack([body(p),leaves(p),np.minimum(o,band(p)),pads(p),r],-1)
    return parts.min(-1),parts.argmin(-1)

ALB=np.array([[1.0,.36,.13],[.13,.24,.05],[.80,.78,.75],[.035,.033,.036],[1.0,.36,.13]])
SPEC=np.array([.34,.25,.75,.18,.6]); GLOSS=np.array([64,18,70,14,60])

def face(p,n,speaking):
    """Mask of the drawn face on the front of the fruit: two closed lids (downward arcs with lashes) and a mouth."""
    x,y,z=p[...,0],p[...,1],p[...,2]
    front=(z>0)
    ax=np.abs(x)
    ex,ey,er=.37,.0,.165
    r=length(ax-ex,y-ey-.05)
    lid=(np.abs(r-er)<.026)&(y<ey+.01)
    lid|=(length(np.abs(ax-ex)-er,y-ey-.01)<.026)
    # one lash at the outer corner, the wing of the brand's eye
    a0=np.array([ex+.150,ey-.030]); a1=np.array([ex+.245,ey-.085])
    pa=np.stack([ax-a0[0],y-a0[1]],-1); ba=a1-a0
    hh=np.clip((pa@ba)/(ba@ba),0,1)
    lid|=np.linalg.norm(pa-ba*hh[...,None],axis=-1)<.024*(1-.45*hh)
    if speaking:
        m=length(x/1.0,(y+.31)/.86)<.105
    else:
        rr=length(x,y+.13)
        m=(np.abs(rr-.165)<.021)&(y<-.245)
        m|=length(ax-.119,y+.245)<.021
    return (lid&front),(m&front)

def shade(args):
    y0,y1,W,H,SS,speaking=args
    ys,xs=np.mgrid[y0*SS:y1*SS,0:W*SS]
    u=(xs+.5)/(W*SS)*2-1; v=1-(ys+.5)/(H*SS)*2
    f=3.7
    yaw,pit=np.radians(-13),np.radians(13)
    cy,sy,cp,sp=np.cos(yaw),np.sin(yaw),np.cos(pit),np.sin(pit)
    R=np.array([[cy,0,sy],[0,1,0],[-sy,0,cy]])@np.array([[1,0,0],[0,cp,-sp],[0,sp,cp]])
    ro=R@np.array([0,0,5.6])+np.array([0,.13,0])
    rd=norm(np.stack([u,v,-np.full_like(u,f)],-1))@R.T
    P=rd.shape[:-1]; t=np.full(P,3.6); hit=np.zeros(P,bool); alive=np.ones(P,bool)
    for _ in range(130):
        p=ro+rd*t[...,None]
        idx=np.where(alive)
        if idx[0].size==0: break
        d,_m=scene(p[idx]); t[idx]+=d*.7
        h=d<.0012; far=t[idx]>8
        a=alive[idx]; hit[idx]|=h; a&=~(h|far); alive[idx]=a
    img=np.zeros(P+(4,))
    ii=np.where(hit)
    if ii[0].size==0: return img
    p=ro+rd[ii]*t[ii][:,None]; dvec=rd[ii]
    e=.0015
    def g(q): return scene(q)[0]
    n=norm(np.stack([g(p+np.eye(3)[k]*e)-g(p-np.eye(3)[k]*e) for k in range(3)],-1))
    m=scene(p)[1]; alb=ALB[m].copy()
    b=m==0
    # ripening: deeper red-orange low and at the sides, a yellow blush near the top
    h=np.clip((p[:,1]+.9)/1.8,0,1)[:,None]
    ripe=np.array([.80,.085,.018])*(1-h)+np.array([1.0,.235,.045])*h
    alb=np.where(b[:,None],ripe,alb)
    lid,mouth=face(p,n,speaking)
    ink=np.array([.12,.028,.018])
    fm=(b&(lid|mouth)); alb[fm]=ink
    cheek=np.exp(-(((np.abs(p[:,0])-.60)/.13)**2+((p[:,1]+.17)/.085)**2))*(p[:,2]>0)*b
    alb=alb*(1-.22*cheek[:,None])+np.array([1.0,.06,.05])*.22*cheek[:,None]
    L1=norm(np.array([-.55,.85,.75])); L2=norm(np.array([.9,.15,.25])); L3=norm(np.array([-.35,.25,-1.0]))
    # soft shadow and occlusion
    sh=np.ones(len(p)); tt=np.full(len(p),.03)
    for _ in range(26):
        d=g(p+n*.01+L1*tt[:,None]); sh=np.minimum(sh,np.clip(4*d/tt,0,1)); tt+=np.clip(d,.02,.16)
    ao=np.ones(len(p))
    for i,s in enumerate((.04,.10,.2,.34)):
        ao-=np.clip(s-g(p+n*s),0,1)*(1.5/(2**i*.75+.6))
    ao=np.clip(ao,.15,1)
    wrap=.28
    dif=np.clip((n@L1+wrap)/(1+wrap),0,1)*(.5+.5*sh)
    fill=np.clip(n@L2,0,1); rim=np.clip(n@L3,0,1)
    sky=.5+.5*n[:,1]
    fres=(1-np.clip(-(n*dvec).sum(-1),0,1))**4
    col=alb*(1.28*dif[:,None]*np.array([1.0,.95,.88])+.22*fill[:,None]*np.array([.75,.6,1.0])+ .26*sky[:,None]*np.array([.85,.88,1.0])*ao[:,None]+.06*ao[:,None])
    col*= (.45+.55*ao)[:,None]
    hv=norm(L1-dvec); sp1=np.clip((n*hv).sum(-1),0,1)**GLOSS[m]*SPEC[m]*(.4+.6*sh)
    sp1*=np.where(fm,.25,1)
    col+=sp1[:,None]*np.array([1,.96,.9])*.75
    col+=(fres*.30+rim*.30)[:,None]*np.array([1.0,.62,.45])*ao[:,None]
    col=(col*(2.51*col+.03))/(col*(2.43*col+.59)+.14)
    img[ii]=np.concatenate([np.clip(col,0,1)**(1/2.2),np.ones((len(p),1))],-1)
    return img

def render(size,ss,speaking):
    rows=[(i,min(i+16,size),size,size,ss,speaking) for i in range(0,size,16)]
    with ProcessPoolExecutor(8) as ex: a=np.concatenate(list(ex.map(shade,rows)),0)
    pm=a.copy(); pm[...,:3]*=pm[...,3:]
    pm=pm.reshape(size,ss,size,ss,4).mean((1,3))
    al=pm[...,3:]; rgb=np.where(al>0,pm[...,:3]/np.maximum(al,1e-6),0)
    return Image.fromarray((np.concatenate([rgb,al],-1)*255+.5).astype('uint8'),'RGBA')

REPO = pathlib.Path(__file__).resolve().parents[2]
BRAND = REPO / "design/assets/brand"
ANDROID = REPO / "android-app/app/src/main/res/drawable/psytify_dj_icon.png"
# `primary_container` of design/src/identity/scheme.rs, the ground of the icon.
GROUND = (0x4A, 0x28, 0x1B, 255)


def fitted(image, side, share):
    """`image` trimmed to its drawing, scaled to `share` of a transparent square of `side` px, centred."""
    image = image.crop(image.getbbox())
    k = side * share / max(image.size)
    image = image.resize((round(image.width * k), round(image.height * k)), Image.LANCZOS)
    out = Image.new("RGBA", (side, side), (0, 0, 0, 0))
    out.alpha_composite(image, ((side - image.width) // 2, (side - image.height) // 2))
    return out


def bleed(image, steps=6):
    """The drawing's colour carried a few pixels out, under alpha 0: a renderer that filters before it multiplies
    by alpha would otherwise mix in the black of the empty pixels, and draw a dotted edge on a light ground."""
    pixels = np.asarray(image).astype(float)
    alpha, colour = pixels[..., 3], pixels[..., :3].copy()
    known = alpha >= 32
    for _ in range(steps):
        near = np.pad(known, 1).astype(float)
        tint = np.pad(colour * known[..., None], ((1, 1), (1, 1), (0, 0)))
        shifts = [(y, x) for y in (-1, 0, 1) for x in (-1, 0, 1) if (y, x) != (0, 0)]
        count = sum(np.roll(near, s, (0, 1)) for s in shifts)[1:-1, 1:-1]
        total = sum(np.roll(tint, s, (0, 1)) for s in shifts)[1:-1, 1:-1]
        grow = ~known & (count > 0)
        colour[grow] = total[grow] / count[grow][:, None]
        known |= grow
    return Image.fromarray(np.dstack([colour, alpha]).round().astype(np.uint8), "RGBA")


if __name__ == "__main__":
    poses = {"listening": render(840, 2, False), "speaking": render(840, 2, True)}
    for name, image in poses.items():
        bleed(fitted(image, 512, 0.94)).save(BRAND / f"psytify-dj-{name}.png", optimize=True)
    for path, side in ((BRAND / "psytify-dj-icon.png", 256), (ANDROID, 512)):
        icon = Image.new("RGBA", (side, side), GROUND)
        icon.alpha_composite(fitted(poses["listening"], side, 0.88))
        icon.convert("RGB").save(path, optimize=True)
