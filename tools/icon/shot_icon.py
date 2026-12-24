import cairocffi as cairo, sys
ORANGE=(0xE0/255,0x6C/255,0x4C/255); PAPER=(0xFA/255,0xF3/255,0xE6/255); DARK=(0x24/255,0x26/255,0x2B/255); INK=(0x4A/255,0x4C/255,0x55/255)
def rrect(c,x,y,w,h,r):
    c.new_sub_path(); c.arc(x+w-r,y+r,r,-1.5708,0); c.arc(x+w-r,y+h-r,r,0,1.5708); c.arc(x+r,y+h-r,r,1.5708,3.1416); c.arc(x+r,y+r,r,3.1416,4.7124); c.close_path()
def draw(size,out):
    """C2: two rounded crop marks (the crop sign), paper and orange, on the dark tile. Picked 2026-12-19."""
    s=size/256; surf=cairo.ImageSurface(cairo.FORMAT_ARGB32,size,size); c=cairo.Context(surf)
    c.scale(256/240,256/240); c.translate(-8*s,-8*s)  # the tile fills the whole icon
    rrect(c,8*s,8*s,240*s,240*s,52*s); c.set_source_rgb(*DARK); c.fill()
    c.set_line_cap(cairo.LINE_CAP_ROUND); c.set_line_join(cairo.LINE_JOIN_ROUND); c.set_line_width(24*s)
    c.set_source_rgb(*PAPER); c.move_to(84*s,40*s); c.line_to(84*s,172*s); c.line_to(216*s,172*s); c.stroke()
    c.set_source_rgb(*ORANGE); c.move_to(40*s,84*s); c.line_to(172*s,84*s); c.line_to(172*s,216*s); c.stroke()
    surf.write_to_png(out)
A=sys.argv[1]
draw(256,A+'/icon256.png'); draw(512,A+'/icon512.png')
from PIL import Image
im=Image.open(A+'/icon256.png').convert('RGBA'); open(A+'/icon256.rgba','wb').write(im.tobytes())
im.save(A+'/icon.ico',format='ICO',sizes=[(16,16),(24,24),(32,32),(48,48),(64,64),(128,128),(256,256)])
for n in (16,32,48): draw(n,f'/tmp/si{n}.png')
