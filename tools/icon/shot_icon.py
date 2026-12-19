import cairocffi as cairo, sys
ORANGE=(0xE0/255,0x6C/255,0x4C/255); PAPER=(0xFA/255,0xF3/255,0xE6/255); DARK=(0x24/255,0x26/255,0x2B/255); INK=(0x4A/255,0x4C/255,0x55/255)
def rrect(c,x,y,w,h,r):
    c.new_sub_path(); c.arc(x+w-r,y+r,r,-1.5708,0); c.arc(x+w-r,y+h-r,r,0,1.5708); c.arc(x+r,y+h-r,r,1.5708,3.1416); c.arc(x+r,y+r,r,3.1416,4.7124); c.close_path()
def draw(size,out):
    s=size/256; surf=cairo.ImageSurface(cairo.FORMAT_ARGB32,size,size); c=cairo.Context(surf)
    rrect(c,8*s,8*s,240*s,240*s,52*s); c.set_source_rgb(*DARK); c.fill()
    # the picked area: a light card
    x,y,w,h=48*s,56*s,160*s,124*s
    rrect(c,x,y,w,h,10*s); c.set_source_rgb(*PAPER); c.fill()
    # content lines inside
    c.set_line_cap(cairo.LINE_CAP_ROUND); c.set_line_width(10*s)
    for i,(f,col) in enumerate([(0.55,ORANGE),(0.75,INK),(0.62,INK)]):
        yy=y+34*s+i*28*s; c.set_source_rgb(*col); c.move_to(x+24*s,yy); c.line_to(x+24*s+(w-48*s)*f,yy); c.stroke()
    # corner brackets around it
    c.set_source_rgb(*PAPER); c.set_line_width(9*s); c.set_line_cap(cairo.LINE_CAP_ROUND)
    L=26*s; X0,Y0,X1,Y1=x-14*s,y-14*s,x+w+14*s,y+h+14*s
    for (cx,cy,dx,dy) in [(X0,Y0,1,1),(X1,Y0,-1,1),(X0,Y1,1,-1),(X1,Y1,-1,-1)]:
        c.move_to(cx+dx*L,cy); c.line_to(cx,cy); c.line_to(cx,cy+dy*L); c.stroke()
    # orange crosshair at the bottom right corner
    cx,cy,r=X1-6*s,Y1-6*s,30*s
    c.set_source_rgb(*DARK); c.arc(cx,cy,r+8*s,0,6.2832); c.fill()
    c.set_source_rgb(*ORANGE); c.set_line_width(8*s); c.arc(cx,cy,r-8*s,0,6.2832); c.stroke()
    c.set_line_width(7*s)
    for dx,dy in [(1,0),(-1,0),(0,1),(0,-1)]:
        c.move_to(cx+dx*(r-20*s),cy+dy*(r-20*s)); c.line_to(cx+dx*(r+4*s),cy+dy*(r+4*s)); c.stroke()
    c.arc(cx,cy,4*s,0,6.2832); c.fill()
    surf.write_to_png(out)
A=sys.argv[1]
draw(256,A+'/icon256.png'); draw(512,A+'/icon512.png')
from PIL import Image
im=Image.open(A+'/icon256.png').convert('RGBA'); open(A+'/icon256.rgba','wb').write(im.tobytes())
im.save(A+'/icon.ico',format='ICO',sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
for n in (16,32,48): draw(n,f'/tmp/si{n}.png')
