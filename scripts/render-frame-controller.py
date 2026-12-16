import math
import struct
import sys
import zlib
from pathlib import Path

MODELS = Path('/opt/steamvr/drivers/frame_controller/resources/rendermodels')
WIDTH, HEIGHT = 280, 490

def dot(a, b):
    return sum(x*y for x, y in zip(a, b))

def cross(a, b):
    return (a[1]*b[2]-a[2]*b[1], a[2]*b[0]-a[0]*b[2], a[0]*b[1]-a[1]*b[0])

def normalized(vector):
    norm = math.sqrt(dot(vector, vector))
    return tuple(x/norm for x in vector)

def load_mesh(path):
    verts, normals, faces = [], [], []
    with path.open() as stream:
        for line in stream:
            fields = line.split()
            if not fields:
                continue
            if fields[0] == 'v':
                verts.append(tuple(map(float, fields[1:4])))
            elif fields[0] == 'vn':
                normals.append(tuple(map(float, fields[1:4])))
            elif fields[0] == 'f':
                indices = [tuple(map(int, value.split('/'))) for value in fields[1:]]
                for n in range(1, len(indices)-1):
                    faces.append((indices[0], indices[n], indices[n+1]))
    return verts, normals, faces

def save_png(path, pixels):
    def block(name, data):
        return struct.pack('>I', len(data)) + name + data + struct.pack('>I', zlib.crc32(name+data))
    stride = WIDTH*4
    rows = b''.join(b'\0'+pixels[y:y+stride] for y in range(0, len(pixels), stride))
    path.write_bytes(b'\x89PNG\r\n\x1a\n' +
        block(b'IHDR', struct.pack('>IIBBBBB', WIDTH,HEIGHT,8,6,0,0,0)) +
        block(b'IDAT', zlib.compress(rows, 9)) + block(b'IEND', b''))

def render(side, output, angle):
    name = f'frame_controller_{side}'
    verts, normals, faces = load_mesh(MODELS/name/(name+'.obj'))
    view = normalized(((1 if side == 'left' else -1)*math.sin(angle), math.cos(angle), .08))
    right = normalized(cross((0,0,-1), view))
    up = cross(view, right)
    projected = [(dot(v,right), -dot(v,up), dot(v,view)) for v in verts]
    x0, y0 = (min(p[axis] for p in projected) for axis in (0,1))
    x1, y1 = (max(p[axis] for p in projected) for axis in (0,1))
    scale = min((WIDTH-18)/(x1-x0), (HEIGHT-18)/(y1-y0))
    points = [(WIDTH/2+(x-(x1+x0)/2)*scale, HEIGHT/2+(y-(y1+y0)/2)*scale, z)
              for x,y,z in projected]
    light = normalized(tuple(.65*view[i]-.42*right[i]+.62*up[i] for i in range(3)))
    shades = [max(0, dot(normal,light)) for normal in normals]
    pixels = bytearray(WIDTH*HEIGHT*4)
    depth = [-math.inf]*(WIDTH*HEIGHT)
    for face in faces:
        a,b,c = [points[ref[0]-1] for ref in face]
        denom = (b[1]-c[1])*(a[0]-c[0])+(c[0]-b[0])*(a[1]-c[1])
        if abs(denom)<1e-9:
            continue
        shade = [shades[ref[-1]-1] for ref in face]
        for y in range(max(0,int(min(a[1],b[1],c[1]))), min(HEIGHT,math.ceil(max(a[1],b[1],c[1])))):
            for x in range(max(0,int(min(a[0],b[0],c[0]))), min(WIDTH,math.ceil(max(a[0],b[0],c[0])))):
                s=((b[1]-c[1])*(x+.5-c[0])+(c[0]-b[0])*(y+.5-c[1]))/denom
                t=((c[1]-a[1])*(x+.5-c[0])+(a[0]-c[0])*(y+.5-c[1]))/denom
                u=1-s-t
                if min(s,t,u)<-1e-6:
                    continue
                z=s*a[2]+t*b[2]+u*c[2]
                i=y*WIDTH+x
                if z<=depth[i]:
                    continue
                depth[i]=z
                intensity=s*shade[0]+t*shade[1]+u*shade[2]
                pixels[4*i:4*i+4]=bytes((int(48+145*intensity),int(61+147*intensity),int(78+147*intensity),255))
    save_png(output, pixels)

out = Path(sys.argv[1])
out.mkdir(parents=True, exist_ok=True)
angle=math.radians(float(sys.argv[2])) if len(sys.argv)>2 else math.radians(63)
for side in ('left','right'):
    render(side, out/f'{side}.png', angle)
