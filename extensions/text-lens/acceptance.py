from pathlib import Path
import json
import shutil
import extensions as ext
from package_testkit import invoke_report, fields, unpack

SAMPLE = "sample.txt"

def test_worker(worker, work):
    text = "Hello world\r\n中文\nlast"
    source = work / "中文样例.txt"
    source.write_bytes(text.encode("utf-8"))
    inputs = [(source.name,source)]
    result = fields(invoke_report(worker,inputs,"tool","text-statistics"))
    assert result["总行数"] == 3 and result["总字符数"] == len(text)
    assert result["总汉字数"] == 2 and result["总词数"] == 5
    assert result["最长行字符数"] == 11, result
    meta = fields(invoke_report(worker,inputs,"inspector","text-metadata"))
    assert meta["文件名"] == source.name and meta["编码"] == "UTF-8"
    assert meta["换行符"] == "混合" and meta["含 BOM"] is False and meta["末尾换行"] is False

    utf16 = work / "utf16.txt"
    utf16.write_bytes(b"\xff\xfe" + "第一行\r\n第二行\r\n".encode("utf-16le"))
    meta = fields(invoke_report(worker,[(utf16.name,utf16)],"inspector","text-metadata"))
    assert meta["编码"] == "UTF-16 LE" and meta["含 BOM"] is True and meta["换行符"] == "CRLF"
    assert meta["行数"] == 2 and meta["末尾换行"] is True

    structure = work / "结构.json"
    structure.write_text('{"title":"x","list":[1,{"flag":true}]}',encoding="utf-8")
    json_report = fields(invoke_report(worker,[(structure.name,structure)],"inspector","json-structure"))
    assert json_report["JSON 有效"] is True and json_report["根类型"] == "对象"
    assert json_report["根项目数"] == 2 and json_report["结构节点数"] == 6
    assert set(json_report["根键示例"].split("、")) == {"list","title"}
    broken = work / "broken.json"
    broken.write_text('{"bad":',encoding="utf-8")
    invoke_report(worker,[(broken.name,broken)],"inspector","json-structure",expected=False)

    first = fields(invoke_report(worker,inputs,"background","text-snapshot"))
    source.write_text("你好\n",encoding="utf-8",newline="\n")
    second = fields(invoke_report(worker,inputs,"background","text-snapshot"))
    assert first["总行数"] == 3 and second["总行数"] == 1
    assert first["总字符数"] != second["总字符数"]

    batch = fields(invoke_report(worker,inputs+[(utf16.name,utf16)],"tool","text-statistics"))
    assert batch["文件数"] == 2 and batch["总行数"] == 3
    wrong = work / "bytes.txt"
    wrong.write_bytes(b"hello\x00\xff")
    invoke_report(worker,[(wrong.name,wrong)],"tool","text-statistics",expected=False)
    invoke_report(worker,[("unsupported.bin",source)],"tool","text-statistics",expected=False)

    many = []
    for i in range(16):
        path = work / f"test-{i}.txt"
        path.write_text("test",encoding="utf-8")
        many.append((path.name,path))
    batch = fields(invoke_report(worker,many,"tool","text-statistics"))
    assert batch["文件数"] == 16 and batch["总词数"] == 16
    assert len(batch) <= 128
    limit = work / "large.txt"
    with limit.open("wb") as s:
        s.seek(8*1024*1024)
        s.write(b"x")
    invoke_report(worker,[(limit.name,limit)],"tool","text-statistics",expected=False)
    quality=work/"format.txt"
    quality.write_bytes(b"text \r\n\t\nline\t\nfinal")
    fields_now=fields(invoke_report(worker,[(quality.name,quality)],"inspector","text-quality"))
    assert fields_now["行数"] == 4 and fields_now["空白行数"] == 1
    assert fields_now["尾部空白行数"] == 3 and fields_now["制表符数"] == 2
    assert fields_now["混合换行"] is True and fields_now["最长行字符数"] == 5
    print("Text Lens: real Unicode counts, multi-file totals, UTF16 BOM, JSON structure, changing snapshot, invalid encoding/format/size checked")
    return 14

def test_update(work):
    old = unpack("text-lens", work/"old", "1.0.0")
    new = unpack("text-lens", work/"new", "1.1.0")
    source = work/"update-format.txt"
    source.write_bytes(b"a \r\n\t\nlast")
    inputs=[(source.name,source)]
    invoke_report(old,inputs,"inspector","text-quality",expected=False)
    quality=fields(invoke_report(new,inputs,"inspector","text-quality"))
    assert quality["空白行数"] == 1 and quality["尾部空白行数"] == 2 and quality["混合换行"] is True
    before=fields(invoke_report(old,inputs,"tool","text-statistics"))
    after=fields(invoke_report(new,inputs,"tool","text-statistics"))
    assert before==after
    print("Text Lens actual V2 1.0.0->1.1.0: new inspector capability registered in manifest and returns true quality metrics; original tool result unchanged")
    return 4
