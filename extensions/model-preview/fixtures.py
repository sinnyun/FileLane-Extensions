"""Synthetic, public-domain geometry fixtures for the supported Assimp importers."""
from pathlib import Path
import base64
import json
import struct
import zlib

POSITIONS=[(0.,0.,0.),(1.5,0.,0.),(0.,1.3,0.),(0.,0.,1.1)]
FACES=[(0,2,1),(0,1,3),(1,2,3),(2,0,3)]

def make_extra_formats(work:Path):
    # Mesh root and nested triangular mesh, standard 3DS chunk structure.
    def chunk(tag,data):return struct.pack("<HI",tag,len(data)+6)+data
    verts=chunk(0x4110,struct.pack("<H",4)+b"".join(struct.pack("<3f",*v) for v in POSITIONS))
    faces=chunk(0x4120,struct.pack("<H",4)+b"".join(struct.pack("<4H",*f,0) for f in FACES))
    model=chunk(0x4000,b"tetrahedron\0"+chunk(0x4100,verts+faces))
    ds=work/"tetra.3ds";ds.write_bytes(chunk(0x4d4d,chunk(0x0002,struct.pack("<I",3))+chunk(0x3d3d,model)))
    ply=work/"tetra.ply";ply.write_text("""ply
format ascii 1.0
element vertex 4
property float x
property float y
property float z
property uchar red
property uchar green
property uchar blue
element face 4
property list uchar int vertex_indices
end_header
0 0 0 255 0 0
1.5 0 0 255 0 0
0 1.3 0 100 220 50
0 0 1.1 0 60 255
3 0 2 1
3 0 1 3
3 1 2 3
3 2 0 3
""",encoding="utf8")
    dae=work/"tetra.dae";dae.write_text("""<?xml version="1.0" encoding="utf-8"?>
<COLLADA xmlns="http://www.collada.org/2005/11/COLLADASchema" version="1.4.1">
<asset><contributor><authoring_tool>FileLane synthetic fixture</authoring_tool></contributor>
<created>2020-01-01T00:00:00Z</created><modified>2020-01-01T00:00:00Z</modified><unit meter="1" name="meter"/><up_axis>Y_UP</up_axis></asset>
<library_geometries><geometry id="geom" name="tetra"><mesh>
<source id="pos"><float_array id="pos-array" count="12">0 0 0 1.5 0 0 0 1.3 0 0 0 1.1</float_array>
<technique_common><accessor source="#pos-array" count="4" stride="3"><param name="X" type="float"/><param name="Y" type="float"/><param name="Z" type="float"/></accessor></technique_common></source>
<vertices id="verts"><input semantic="POSITION" source="#pos"/></vertices>
<triangles count="4"><input semantic="VERTEX" source="#verts" offset="0"/><p>0 2 1 0 1 3 1 2 3 2 0 3</p></triangles>
</mesh></geometry></library_geometries>
<library_visual_scenes><visual_scene id="scene"><node id="root"><instance_geometry url="#geom"/></node></visual_scene></library_visual_scenes>
<scene><instance_visual_scene url="#scene"/></scene>
</COLLADA>
""",encoding="utf8")
    fbx=work/"tetra.fbx";fbx.write_text("""; FBX 7.4.0 project file
FBXHeaderExtension:  {
    FBXHeaderVersion: 1003
    FBXVersion: 7400
}
GlobalSettings:  {
    Version: 1000
    Properties70:  {
        P: "UpAxis", "int", "Integer", "",1
        P: "UpAxisSign", "int", "Integer", "",1
        P: "FrontAxis", "int", "Integer", "",2
        P: "FrontAxisSign", "int", "Integer", "",-1
        P: "CoordAxis", "int", "Integer", "",0
        P: "CoordAxisSign", "int", "Integer", "",1
        P: "UnitScaleFactor", "double", "Number", "",1
    }
}
Documents:  {
    Count: 1
    Document: 1, "Scene", "Scene" {
        RootNode: 0
    }
}
Definitions:  {
    Version: 100
    Count: 2
    ObjectType: "Geometry" { Count: 1 }
    ObjectType: "Model" { Count: 1 }
}
Objects:  {
    Geometry: 101, "Geometry::tetra", "Mesh" {
        GeometryVersion: 124
        Vertices: *12 {
            a: 0,0,0,1.5,0,0,0,1.3,0,0,0,1.1
        }
        PolygonVertexIndex: *12 {
            a: 0,2,-2,0,1,-4,1,2,-4,2,0,-4
        }
    }
    Model: 102, "Model::tetra", "Mesh" {
        Version: 232
        Properties70:  {
            P: "Lcl Translation","Lcl Translation","","A",0,0,0
            P: "Lcl Rotation","Lcl Rotation","","A",0,0,0
            P: "Lcl Scaling","Lcl Scaling","","A",1,1,1
        }
        Shading: T
        Culling: "CullingOff"
    }
}
Connections:  {
    C: "OO",101,102
    C: "OO",102,0
}
""",encoding="utf8")
    # Independently build the FBX 7.4 binary node hierarchy (absolute node ends).
    def prop(v):
        if isinstance(v,str):
            b=v.encode();return b"S"+struct.pack("<I",len(b))+b
        if isinstance(v,float):return b"D"+struct.pack("<d",v)
        if isinstance(v,int):return b"I"+struct.pack("<i",v)
        fmt,values=v
        if fmt=="L": return b"L"+struct.pack("<q",values)
        body=struct.pack("<"+str(len(values))+fmt,*values)
        return fmt.encode()+struct.pack("<III",len(values),0,len(body))+body
    def node(name,*props,children=()):return (name,props,children)
    def emit(x,start):
        name,props,children=x;nb=name.encode();p=b"".join(prop(v) for v in props)
        b=bytes();at=start+13+len(nb)+len(p)
        for child in children:
            c=emit(child,at+len(b));b+=c
        if children:b+=b"\0"*13
        end=at+len(b)
        return struct.pack("<IIIB",end,len(props),len(p),len(nb))+nb+p+b
    items=[node("FBXHeaderExtension",children=[node("FBXHeaderVersion",1003),node("FBXVersion",7400)]),
           node("GlobalSettings",children=[node("Version",1000),node("Properties70",children=[node("P","UpAxis","int","Integer","",1),node("P","UpAxisSign","int","Integer","",1),node("P","CoordAxis","int","Integer","",0),node("P","CoordAxisSign","int","Integer","",1),node("P","FrontAxis","int","Integer","",2),node("P","FrontAxisSign","int","Integer","",-1)])]),
           node("Objects",children=[node("Geometry",("L",101),"Geometry::tetra","Mesh",children=[node("GeometryVersion",124),node("Vertices",("d",[p for v in POSITIONS for p in v])),node("PolygonVertexIndex",("i",[x for a,b,c in FACES for x in (a,b,-c-1)]))]),node("Model",("L",102),"Model::tetra","Mesh",children=[node("Version",232)])]),
           node("Connections",children=[node("C","OO",("L",101),("L",102)),node("C","OO",("L",102),("L",0))])]
    data=b"Kaydara FBX Binary  \0\x1a\0"+struct.pack("<I",7400)
    for item in items:data+=emit(item,len(data))
    data+=b"\0"*13
    binary_fbx=work/"tetra-binary.fbx";binary_fbx.write_bytes(data)
    binary_ply=work/"tetra-binary.ply"
    header=b"ply\nformat binary_little_endian 1.0\nelement vertex 4\nproperty float x\nproperty float y\nproperty float z\nelement face 4\nproperty list uchar int vertex_indices\nend_header\n"
    binary_ply.write_bytes(header+b"".join(struct.pack("<3f",*v) for v in POSITIONS)+b"".join(struct.pack("<B3i",3,*f) for f in FACES))
    return [fbx,binary_fbx,ds,dae,ply,binary_ply]

def checker_gltf(work:Path):
    # 2x2 RGBA physical base-color texture, deliberately asymmetric; no image dependency.
    rgba=bytes([255,0,0,255,0,255,0,255,0,0,255,255,255,220,0,255])
    def chunk(tag,body):return struct.pack(">I",len(body))+tag+body+struct.pack(">I",zlib.crc32(tag+body)&0xffffffff)
    png=b"\x89PNG\r\n\x1a\n"+chunk(b"IHDR",struct.pack(">IIBBBBB",2,2,8,6,0,0,0))+chunk(b"IDAT",zlib.compress(b"\0"+rgba[:8]+b"\0"+rgba[8:]))+chunk(b"IEND",b"")
    positions=[(-1.,-1.,0.),(1.,-1.,0.),(1.,1.,0.),(-1.,1.,0.)]
    uv=[(0.,1.),(1.,1.),(1.,0.),(0.,0.)]
    body=b"".join(struct.pack("<3f",*v) for v in positions)+b"".join(struct.pack("<2f",*v) for v in uv)+struct.pack("<6H",0,1,2,0,2,3)
    data={"asset":{"version":"2.0"},"scenes":[{"nodes":[0]}],"scene":0,"nodes":[{"mesh":0}],
          "meshes":[{"primitives":[{"attributes":{"POSITION":0,"TEXCOORD_0":1},"indices":2,"material":0}]}],
          "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[1.,0.95,0.95,1.],"metallicFactor":0.15,"roughnessFactor":0.7,"baseColorTexture":{"index":0}}}],
          "textures":[{"source":0}],"images":[{"uri":"data:image/png;base64,"+base64.b64encode(png).decode()}],
          "buffers":[{"byteLength":len(body),"uri":"data:application/octet-stream;base64,"+base64.b64encode(body).decode()}],
          "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":48},{"buffer":0,"byteOffset":48,"byteLength":32},{"buffer":0,"byteOffset":80,"byteLength":12}],
          "accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,0]},
                       {"bufferView":1,"componentType":5126,"count":4,"type":"VEC2"},
                       {"bufferView":2,"componentType":5123,"count":6,"type":"SCALAR"}]}
    p=work/"checker.gltf";p.write_text(json.dumps(data),encoding="utf8")
    # Same exact texture bytes stored in a binary GLB bufferView.
    tex_offset=len(body);body+=png;body+=b"\0"*((-len(body))%4)
    data["buffers"]=[{"byteLength":len(body)}]
    data["bufferViews"].append({"buffer":0,"byteOffset":tex_offset,"byteLength":len(png)})
    data["images"]=[{"mimeType":"image/png","bufferView":3}]
    text=json.dumps(data).encode();text+=b" "*((-len(text))%4)
    glb=work/"checker.glb";glb.write_bytes(struct.pack("<4sII",b"glTF",2,12+8+len(text)+8+len(body))+struct.pack("<I4s",len(text),b"JSON")+text+struct.pack("<I4s",len(body),b"BIN\0")+body)
    return p,rgba

def validate_v4(data):
    assert data[:8]==b"FLMESH02"
    n,m,t,reserved=struct.unpack_from("<4I",data,8);assert 1<=n<=250000 and 1<=m<=128 and 0<=t<=32 and reserved==0
    materials=list(struct.iter_unpack("<IIIffBBBB",data[24:24+24*m]))
    off=24+24*m
    vertices=list(struct.iter_unpack("<8fBBBB",data[off:off+108*n]))
    off+=108*n
    textures=[]
    for _ in range(t):
        w,h=struct.unpack_from("<2I",data,off);off+=8
        textures.append((w,h,data[off:off+4*w*h]));off+=4*w*h
    assert off==len(data)
    assert sum(r[1] for r in materials)==n
    assert all(r[2]==0xffffffff or r[2]<t for r in materials)
    return n,materials,vertices,textures
