"""Worker acceptance using synthesized geometry (no downloaded/private models)."""
from pathlib import Path
import base64
import json
import math
import shutil
import struct
import subprocess
import time

import extensions as ext
from package_testkit import png, invoke, invoke_report
import sys
sys.path.insert(0,str(Path(__file__).resolve().parent))
from fixtures import make_extra_formats, checker_gltf, validate_v4

SAMPLE = "sample.obj"


def run_model(worker, source, dest, success=True, **overrides):
    before = ext.digest(source) if source.exists() else None
    req = {"protocolVersion":3,"operation":"model","path":str(source.resolve()),"outputPath":str(dest.resolve()), **overrides}
    res = subprocess.run([worker],input=json.dumps(req)+"\n",capture_output=True,text=True,encoding="utf-8",timeout=15,check=True)
    parsed=json.loads(res.stdout)
    assert parsed["ok"] is success, parsed
    if before: assert ext.digest(source)==before
    if not success:return
    data=dest.read_bytes()
    if req["protocolVersion"]==4:
        return validate_v4(data)
    assert data[:8]==b"FLMESH01"
    count=struct.unpack_from("<I",data,8)[0]
    assert 1<=count<=250_000 and len(data)==12+count*84
    vertices=list(struct.iter_unpack("<ffffffBBBB",data[12:]))
    for v in vertices:
        assert all(math.isfinite(a) and abs(a)<=1 for a in v[:6])
        assert 0.9 <= math.sqrt(sum(a*a for a in v[3:6])) <= 1.1 and v[-1]==255
    for i in range(3):
        lo,hi=min(v[i] for v in vertices),max(v[i] for v in vertices)
        assert abs(hi+lo)<0.0001
    assert abs(max(abs(a) for v in vertices for a in v[:3])-1)<0.0001
    return count,vertices


def make_stl(work):
    path = work/"三维四面体.stl"
    vertices=[(0,0,0),(2,0,0),(0,3,0),(0,0,4)]
    faces=[(0,2,1),(0,1,3),(1,2,3),(2,0,3)]
    data=bytearray(b"fixture tetrahedron".ljust(80,b"\0"))+struct.pack("<I",4)
    for ia,ib,ic in faces:
        data.extend(struct.pack("<12fH",0,0,0,*vertices[ia],*vertices[ib],*vertices[ic],0))
    path.write_bytes(data)
    ascii=work/"ascii.stl"
    lines=["solid tetrahedron"]
    for ids in faces:
        lines.extend(["facet normal 0 0 0"," outer loop",*[" vertex "+" ".join(map(str,vertices[i])) for i in ids]," endloop","endfacet"])
    ascii.write_text("\n".join(lines+["endsolid tetrahedron"]),encoding="utf-8")
    return path, ascii


def gltf_model(work):
    pos=[(-1,-1,0),(1,-1,0),(0,1,0),(0,0,1.8)]
    faces=[(0,1,2),(0,3,1),(1,3,2),(2,3,0)]
    body=b"".join(struct.pack("<fff",*v) for v in pos)+b"".join(struct.pack("<HHH",*f) for f in faces)
    root={
        "asset":{"version":"2.0"},"scene":0,"scenes":[{"nodes":[0]}],
        "nodes":[{"translation":[3,2,4],"children":[1,2]},
                 {"mesh":0,"scale":[2,1,1]},{"mesh":0,"scale":[1,1,1],"translation":[6,0,0]}],
        "materials":[{"pbrMetallicRoughness":{"baseColorFactor":[0.15,0.72,0.2,1]}}],
        "meshes":[{"primitives":[{"attributes":{"POSITION":0},"indices":1,"material":0}]}],
        "buffers":[{"byteLength":len(body)}],
        "bufferViews":[{"buffer":0,"byteOffset":0,"byteLength":48,"target":34962},{"buffer":0,"byteOffset":48,"byteLength":24,"target":34963}],
        "accessors":[{"bufferView":0,"componentType":5126,"count":4,"type":"VEC3","min":[-1,-1,0],"max":[1,1,1.8]},
                     {"bufferView":1,"componentType":5123,"count":12,"type":"SCALAR"}]
    }
    text=json.dumps(root).encode()
    text+=b" "*((-len(text))%4)
    glb=work/"场景与变换.glb"
    glb.write_bytes(struct.pack("<4sII",b"glTF",2,12+8+len(text)+8+len(body))+
                    struct.pack("<I4s",len(text),b"JSON")+text+struct.pack("<I4s",len(body),b"BIN\0")+body)
    root["buffers"][0]["uri"]="data:application/octet-stream;base64,"+base64.b64encode(body).decode()
    gltf=work/"embedded.gltf";gltf.write_text(json.dumps(root),encoding="utf-8")
    root["buffers"][0]["uri"]="../secret.bin"
    outside=work/"external.gltf";outside.write_text(json.dumps(root),encoding="utf-8")
    root["buffers"][0]["uri"]="data:application/octet-stream;base64,"+base64.b64encode(body).decode()
    root["nodes"][2]["children"]=[0]
    cyclic=work/"cycle.gltf";cyclic.write_text(json.dumps(root),encoding="utf-8")
    return glb,gltf,outside,cyclic


def check_pixels(path,w,h,multicolor=True):
    pw,ph,pixels=png(path);assert (pw,ph)==(w,h)
    opaque=[c for c in pixels if c[3]]
    assert len(opaque)>w*h*0.03 and len(opaque)<w*h*0.9
    assert (not multicolor or len(set(opaque))>=2) and pixels[0][3]==0
    return opaque


def test_worker(worker, work):
    obj=work/"模型房子.obj";shutil.copyfile(ext.EXTENSIONS/"model-preview"/SAMPLE,obj)
    stl,ascii_stl=make_stl(work);glb,gltf,external,cycle=gltf_model(work)
    n=0
    extras=make_extra_formats(work)
    tex,rgba=checker_gltf(work)
    for src,faces in [(obj,16),(stl,4),(ascii_stl,4),(glb,8),(gltf,8),*( (p,4) for p in extras)]:
        thumbnail,preview=(work/(src.name+".thumb.png"),work/(src.name+".preview.png"))
        t=time.perf_counter()
        invoke(worker,src,thumbnail,width=128,height=128); thumb=check_pixels(thumbnail,128,128)
        assert any(0 < p[3] < 255 for p in thumb), "Thumbnail silhouette was not antialiased"
        invoke(worker,src,preview,"preview",640,480)
        # This tetrahedron's front-facing DAE / uncolored PLY binary triangle
        # occludes its three back faces from the standard camera. Its single
        # physically flat shade is valid; geometry, framing and alpha still
        # checked. Colored/textured fixtures below require multiple colors.
        check_pixels(preview,640,480,multicolor=src.suffix!=".dae" and src.name!="tetra-binary.ply")
        face_count,vertices=run_model(worker,src,work/(src.name+".flmesh"))
        assert face_count==faces,(src,face_count)
        rich=run_model(worker,src,work/(src.name+".v4.flmesh"),protocolVersion=4)
        assert rich[0]==faces
        if src==obj:
            assert any(v[8]>200 and v[9]<160 for v in rich[2]), "OBJ per-vertex color lost"
        if src in [glb,gltf]:
            assert all(v[7]>v[6] and v[7]>v[8] for v in vertices), "glTF base material lost"
        print("model test",src.suffix,faces,"faces, thumb+preview+mesh",(time.perf_counter()-t)*1000,"ms")
        n+=4
    report=invoke_report(worker, [(glb.name,glb)], "inspector","model-metadata")
    fields={x["label"]:x["value"] for x in report["report"]["fields"]}
    assert fields["格式"]=="GLB" and fields["三角形数"]==8 and fields["解析顶点数"]>=8
    assert abs(fields["X 宽度"]-9.0)<1e-4 and abs(fields["Y 高度"]-2.0)<1e-4 and abs(fields["Z 深度"]-1.8)<1e-4
    n+=1
    assert (work/(glb.name+".v4.flmesh")).read_bytes()==(work/(gltf.name+".v4.flmesh")).read_bytes(), "embedded GLTF and GLB scene transformations differ"
    n+=1
    # Material/texture and UV transfer (full 4-pixel checker, not vertex-baked only).
    count,materials,vertices,textures=run_model(worker,tex,work/"checker.flmesh",protocolVersion=4)
    assert count==2 and len(materials)==1 and textures==[(2,2,rgba)]
    assert materials[0][2]==0 and abs(materials[0][3]-.15)<1e-6 and abs(materials[0][4]-.7)<1e-6
    assert all(v[8:11]==(255,255,255) for v in vertices)
    assert {tuple(v[6:8]) for v in vertices}=={(0.,0.),(1.,0.),(0.,1.),(1.,1.)}
    assert {tuple(v[6:8]) for v in vertices if v[0]==-1 and v[1]==-1}=={(0.,1.)}
    tex_png=work/"checker.preview.png";invoke(worker,tex,tex_png,"preview",640,480)
    cp=check_pixels(tex_png,640,480)
    channels=[sum(1 for r,g,b,a in cp if a>=192 and r>g*1.4 and r>b*1.4),
              sum(1 for r,g,b,a in cp if a>=192 and g>r*1.4 and g>b*1.4),
              sum(1 for r,g,b,a in cp if a>=192 and b>r*1.4 and b>g*1.4),
              sum(1 for r,g,b,a in cp if a>=192 and min(r,g)>b*1.4 and abs(r-g)<110)]
    assert all(n>100 for n in channels), f"Checker texture not painted: {channels}"
    glb_checker=tex.with_suffix(".glb")
    glb_mesh=run_model(worker,glb_checker,work/"checker-glb.flmesh",protocolVersion=4)
    assert glb_mesh==(count,materials,vertices,textures)
    n+=4
    for name,content in [
        ("broken.obj",b"v 0 0 0\nf 1 2 4\n"),
        ("nan.obj",b"v nan 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\n"),
        ("empty.obj",b"v 0 0 0\nv 1 0 0\nv 2 0 0\nf 1 2 3\n"),
        ("oversized.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\n"+b"f 1 2 3\n"*250_001),
        ("broken.stl",b"x"*80+struct.pack("<I",250_001)),
        ("broken.glb",b"glTF"+b"\x00"*30),
    ]:
        path=work/name;path.write_bytes(content);failed=work/(name+".flmesh")
        run_model(worker,path,failed,False);assert not failed.exists();n+=1
    for src in (external,cycle):
        dest=work/(src.name+".flmesh");run_model(worker,src,dest,False);assert not dest.exists();n+=1
    # OBJ library reference must be ignored; no sidecar path is ever passed to the OS.
    safe=work/"sidecar.obj";safe.write_bytes(b"mtllib nonexistent/secret.mtl\n"+obj.read_bytes())
    run_model(worker,safe,work/"sidecar.flmesh");n+=1
    sentinel=work/"secret-test.mtl"
    sentinel_model=work/"absolute.obj"
    # Absolute URI points at a *synthetic* MTL next to host's private input.
    sentinel_model.write_text("mtllib "+sentinel.as_posix()+"\nusemtl secret\n"+obj.read_text(encoding="utf8"),encoding="utf8")
    run_model(worker,sentinel_model,work/"abs-missing.flmesh",protocolVersion=4)
    sentinel.write_text("newmtl secret\nKd 1 0 1\n",encoding="utf8")
    run_model(worker,sentinel_model,work/"abs-present.flmesh",protocolVersion=4)
    assert (work/"abs-missing.flmesh").read_bytes()==(work/"abs-present.flmesh").read_bytes(), "Assimp followed external MTL path"
    n+=2
    for extra in ({"protocolVersion":99},{"operation":"preview"},{"path":"relative.obj"},{"outputPath":str(work/"wrong.png")},{"outputPath":"relative.flmesh"},{"unexpected":1}):
        dest=work/"reject.flmesh";run_model(worker,obj,dest,False,**extra);assert not dest.exists();n+=1
    already=work/"already.flmesh";already.write_bytes(b"do not overwrite")
    run_model(worker,obj,already,False);assert already.read_bytes()==b"do not overwrite";n+=1
    print("3D: true PNG depth/light and FLMESH, two STL encodings, GLB/glTF scene transforms+material, invalid/external/cyclic/oversized rejection")
    return n
