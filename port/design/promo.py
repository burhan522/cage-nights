#!/usr/bin/env python3
# Pictures for the project page. NAME is the only thing to change for another name.
import os,sys
from PIL import Image,ImageDraw,ImageFont,ImageFilter
H=os.path.dirname(os.path.abspath(__file__)); NAME=sys.argv[1] if len(sys.argv)>1 else 'VICE CAGE'; HUD=sys.argv[2] if len(sys.argv)>2 else None
O=H+'/github'; os.makedirs(O,exist_ok=True)
def F(px,w=b'Bold'):
    f=ImageFont.truetype(H+'/font/Teko-wght.ttf',px); f.set_variation_by_name(w); return f
def back(W,Hh):
    i=Image.new('RGB',(W,Hh)); d=ImageDraw.Draw(i)
    for y in range(Hh): t=y/Hh; d.line((0,y,W,y),fill=(int(10+22*t),int(16+14*t),int(28+20*t)))
    m=Image.new('RGBA',(W,Hh)); e=ImageDraw.Draw(m); s=Hh//9          # chain-link fence
    for x in range(-Hh,W+Hh,s): e.line((x,0,x+Hh,Hh),fill=(51,219,204,34),width=3); e.line((x+Hh,0,x,Hh),fill=(51,219,204,34),width=3)
    g=Image.new('RGBA',(W,Hh)); q=ImageDraw.Draw(g); q.ellipse((-Hh*.35,-Hh*.2,Hh*1.05,Hh*1.2),fill=(255,150,40,110)); g=g.filter(ImageFilter.GaussianBlur(Hh//6))
    i=i.convert('RGBA'); i.alpha_composite(m); i.alpha_composite(g); return i
def banner(W,Hh,out):
    i=back(W,Hh); L=int(Hh*.72); i.alpha_composite(Image.open(H+'/out/logo.png').convert('RGBA').resize((L,L),Image.LANCZOS),(int(Hh*.12),(Hh-L)//2))
    d=ImageDraw.Draw(i); x=int(Hh*.95); room=W-x-int(Hh*.1); f=F(int(Hh*.46)); f=F(int(Hh*.46*min(1,room/f.getlength(NAME)))); sub='UNDERGROUND CAGE FIGHTS FOR GTA VI  /  PENGVIN ON LINUX'; g=F(int(Hh*.09),b'Medium'); g=F(int(Hh*.09*min(1,room/g.getlength(sub))),b'Medium')
    d.text((x,Hh*.60),NAME,font=f,fill=(255,244,226),anchor='ls',stroke_width=max(2,Hh//110),stroke_fill=(8,12,20)); d.rectangle((x,Hh*.655,x+Hh*.5,Hh*.675),fill=(255,174,41)); d.text((x,Hh*.80),sub,font=g,fill=(51,219,204),anchor='ls')
    i.convert('RGB').save(f'{O}/{out}')
banner(1600,480,'banner.png'); banner(1280,640,'social-preview.png'); Image.open(H+'/out/logo.png').save(O+'/logo.png')
if HUD:
    s=Image.open(HUD).convert('RGB')
    s.crop((320,0,1280,150)).resize((1440,225),Image.LANCZOS).save(O+'/hud-fight.png'); s.crop((460,200+720,820,370+720)).resize((1080,510),Image.LANCZOS).save(O+'/hud-knockout.png'); s.crop((380,1440+645,900,1440+720)).resize((1040,150),Image.LANCZOS).save(O+'/hud-survival.png')
