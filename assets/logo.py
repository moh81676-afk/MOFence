# Regenerates the MO monogram: an M and an O inside a fence panel.
from PIL import Image, ImageDraw
S=1024
im=Image.new('RGBA',(S,S)); d=ImageDraw.Draw(im)
d.rounded_rectangle((32,32,992,992),220,fill='#071B3B',outline='#3976B9',width=36)
d.line([(170,700),(170,330),(330,540),(490,330),(490,700)],fill='#F0F6FF',width=84,joint='curve')
d.ellipse((560,330,870,710),outline='#A8CBEF',width=84)
im.resize((256,256),Image.LANCZOS).save('assets/logo.png')
im.resize((48,48),Image.LANCZOS).save('assets/logo48.png')
im.save('assets/mofence.ico',sizes=[(16,16),(32,32),(48,48),(256,256)])
