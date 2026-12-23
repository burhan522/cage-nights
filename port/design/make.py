#!/usr/bin/env python3
# Draws every picture of the mod: badge, icons, lettering, font. Needs Pillow and rsvg-convert. Font: Teko (OFL).
import os,subprocess,io
from PIL import Image,ImageDraw,ImageFont,ImageFilter
H=os.path.dirname(os.path.abspath(__file__)); O=H+'/out'
os.makedirs(O+'/glyphs',exist_ok=True); os.makedirs(H+'/svg',exist_ok=True)
AMB,TEAL,INK,BONE,RED='#ffae29','#33dbcc','#0c1420','#fff4e2','#ff4a3d'
def octa(r,c=50):
    k=r*0.4142; return ' '.join(f'{c+x:.2f},{c+y:.2f}' for x,y in ((-k,-r),(k,-r),(r,-k),(r,k),(k,r),(-k,r),(-r,k),(-r,-k)))
def fist(col=BONE,line=INK,wrap=AMB):
    s=f'<g stroke="{line}" stroke-width="3" stroke-linejoin="round">'
    s+=f'<path d="M30 66 L70 66 L68 84 L32 84 Z" fill="{wrap}"/>'
    s+=f'<rect x="24" y="38" width="51" height="31" rx="8" fill="{col}"/>'
    for i,(y,h) in enumerate(((27,27),(23,30),(24,29),(29,24))): s+=f'<rect x="{23+i*13}" y="{y}" width="13.6" height="{h}" rx="6" fill="{col}"/>'
    s+=f'<rect x="21" y="48" width="40" height="14" rx="7" fill="{col}"/>'
    s+=f'<path d="M31 72 L69 72 M32 78 L68 78" stroke-width="2.4"/></g>'
    return s
def svg(body,w=100,h=100): return f'<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 {w} {h}">{body}</svg>'
YEL='#ffd21c'
def hard(ink,gap):
    # the badge's fist: cut, not round; spikes on the knuckles
    s=f'<g fill="{ink}" stroke="{gap}" stroke-width="2.6" stroke-linejoin="miter">'
    for i,(y,h) in enumerate(((27,29),(23,33),(24,32),(29,27))):
        x=21+i*14.5; s+=f'<path d="M{x} {y+4} L{x+3.5} {y} L{x+7.2} {y-7} L{x+11} {y} L{x+14.5} {y+4} L{x+14.5} {y+h-4} L{x+11} {y+h} L{x+3.5} {y+h} L{x} {y+h-4} Z"/>'
    s+='<path d="M24 58 L79 52 L79 66 L71 78 L31 78 L22 66 Z"/><path d="M15 53 L21 46 L58 46 L66 53 L59 62 L22 63 Z"/>'
    return s+f'<path d="M31 81 L71 81 L69 91 L33 91 Z"/><path d="M32 86 L70 86" fill="none"/></g>'
def sign(fill,ink):
    return (f'<polygon points="{octa(49.5)}" fill="{ink}"/><polygon points="{octa(45)}" fill="{fill}"/><polygon points="{octa(41)}" fill="{ink}"/><polygon points="{octa(38.6)}" fill="{fill}"/>'
            f'<g transform="translate(50 50) rotate(-7) scale(.87) translate(-49.5 -54)">{hard(ink,fill)}</g>')
badge=sign(YEL,INK)
P={
 'badge':badge,
 'pin':sign('#ffffff','#000000'),   # the map takes the brightness only and adds the pin's colour
 'fist':f'<g transform="translate(0 -4)">{fist()}</g>',
 'coins':''.join(f'<g transform="translate({x} {y})"><ellipse cx="0" cy="7" rx="25" ry="11" fill="{INK}"/><ellipse cx="0" cy="4" rx="24" ry="10" fill="#c97e10"/><ellipse cx="0" cy="0" rx="24" ry="10" fill="{AMB}" stroke="{INK}" stroke-width="2"/><ellipse cx="0" cy="0" rx="15" ry="5.5" fill="none" stroke="#c97e10" stroke-width="2.4"/></g>' for x,y in ((36,78),(36,66),(62,82),(36,54),(62,70),(36,42),(62,58))),
 'trophy':f'<g transform="translate(50 50) scale(1.22) translate(-50 -52)"><g stroke="{INK}" stroke-width="3" stroke-linejoin="round"><path d="M12 38 L88 38 L82 66 L62 62 L38 62 L18 66 Z" fill="#8a4b12"/><polygon points="{octa(27)}" fill="{AMB}"/><polygon points="{octa(18)}" fill="{INK}"/></g><polygon points="50,37 54,46 64,47 56,53 59,63 50,57 41,63 44,53 36,47 46,46" fill="{AMB}"/></g>',
 'warning':f'<polygon points="{octa(46)}" fill="{INK}"/><polygon points="{octa(41)}" fill="{RED}"/><rect x="43" y="22" width="14" height="36" rx="4" fill="{BONE}"/><rect x="43" y="65" width="14" height="13" rx="4" fill="{BONE}"/>',
 'info':f'<polygon points="{octa(46)}" fill="{INK}"/><polygon points="{octa(41)}" fill="{TEAL}"/><rect x="43" y="22" width="14" height="13" rx="4" fill="{INK}"/><rect x="43" y="42" width="14" height="36" rx="4" fill="{INK}"/>',
}
def png(name,size):
    p=f'{H}/svg/{name}.svg'; open(p,'w').write(svg(P[name]))
    return Image.open(io.BytesIO(subprocess.run(['rsvg-convert','-w',str(size),'-h',str(size),p],check=True,capture_output=True).stdout)).convert('RGBA')
for n in P: png(n,192).save(f'{O}/{n}.png')
b=png('pin',256).resize((64,64),Image.LANCZOS); open(O+'/badge.rgba','wb').write(b.tobytes()); png('badge',512).save(O+'/logo.png')
for n in ('fist','trophy','coins','warning','info'): open(f'{O}/card_{n}.rgba','wb').write(png(n,128).tobytes())   # for the game's message cards
def font(px,w=b'Bold'):
    f=ImageFont.truetype(H+'/font/Teko-wght.ttf',px); f.set_variation_by_name(w); return f
# letters: one picture each, white with a dark edge; tinted when drawn. Capitals 0.61 of the height, baseline at 0.817.
for tag,h,ss in (('wS_',93,4),('wL_',334,2)):
    T=h*ss; f=font(1000); cap=-f.getbbox('H',anchor='ls')[1]; f=font(round(1000*0.63*T/cap)); edge=max(1,round(T*0.022)); pad=round(T*0.10)
    for c in range(0x21,0x7f):
        w=round(f.getlength(chr(c)))+pad; im=Image.new('RGBA',(w,T),(0,0,0,0)); d=ImageDraw.Draw(im)
        d.text((pad/2,T*0.817),chr(c),font=f,fill=(255,255,255,255),stroke_width=edge,stroke_fill=(8,12,20,235),anchor='ls')
        im.resize((max(1,round(w/ss)),h),Image.LANCZOS).save(f'{O}/glyphs/{tag}{c:02x}.png',optimize=True)
def word(name,s,h,a,b_):
    W,HH=2200,h*2; f=font(int(HH*1.12)); f=font(int(HH*1.12*min(1,1560/f.getlength(s)))); lay=Image.new('L',(W,HH),0); d=ImageDraw.Draw(lay)
    d.text((W/2,HH*0.56),s,font=f,fill=255,anchor='mm')
    x0,y0,x1,y1=lay.getbbox(); sk=0.16
    lay=lay.transform((W,HH),Image.AFFINE,(1,sk,-sk*HH/2,0,1,0),Image.BICUBIC)
    g=Image.new('RGBA',(W,HH)); px=ImageDraw.Draw(g)
    for y in range(HH):
        t=min(1,max(0,(y-y0)/max(1,y1-y0))); px.line((0,y,W,y),fill=tuple(int(p+(q-p)*t) for p,q in zip(a,b_))+(255,))
    ed=lay.filter(ImageFilter.MaxFilter(17)); out=Image.new('RGBA',(W,HH)); out.paste((10,16,26,240),(0,0),ed); out.paste(g,(0,0),lay)
    cut=ImageDraw.Draw(out)                       # one clean slash through the word
    m=(y0+y1)//2
    cut.polygon([(x0-60,m+22),(x1+60,m-26),(x1+60,m-18),(x0-60,m+30)],fill=(10,16,26,255))
    for sx in (-1,1):                             # three speed bars each side
        e=(x0-50) if sx<0 else (x1+50)
        for i in range(3):
            y=m-46+i*40; L=(150,240,110)[i]; cut.rectangle((min(e,e+sx*L),y,max(e,e+sx*L),y+12),fill=(51,219,204,255))
    out.resize((1100,h),Image.LANCZOS).save(f'{O}/{name}.png')
word('knockout','KNOCKOUT',247,(255,120,60),(225,40,50)); word('winner','WINNER',263,(255,226,130),(255,150,30))
