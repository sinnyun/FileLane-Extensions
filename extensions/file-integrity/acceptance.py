import hashlib
from pathlib import Path
import extensions as ext
from package_testkit import invoke_report, fields

SAMPLE = "sample.txt"

def sha(data):
    return hashlib.sha256(data).hexdigest()

def test_worker(worker, work):
    data = b"actual binary\x00\x01\xF0"
    source = work / "设计源文件.bin"
    source.write_bytes(data)
    second = work / "second.txt"
    second.write_text("a second source",encoding="utf-8")
    inputs=[(source.name,source)]
    one = fields(invoke_report(worker,inputs,"tool","sha256-report"))
    assert one["SHA256"] == sha(data) and one["文件大小"] == len(data)
    batch = fields(invoke_report(worker,inputs+[(second.name,second)],"tool","sha256-report"))
    assert batch["文件数"] == 2 and batch["总字节数"] == len(data)+second.stat().st_size
    assert batch[f"[1] {source.name} · SHA256"] == sha(data)
    assert batch[f"[2] {second.name} · SHA256"] == hashlib.sha256(second.read_bytes()).hexdigest()
    inspector=fields(invoke_report(worker,inputs,"inspector","file-fingerprint"))
    assert inspector["SHA256"] == sha(data) and inspector["文件名"] == source.name

    empty=work/"empty"
    empty.write_bytes(b"")
    assert fields(invoke_report(worker,[(empty.name,empty)],"tool","sha256-report"))["SHA256"] == sha(b"")

    checksum=work/(source.name+".sha256")
    checksum.write_text(sha(data)+"  "+source.name+"\n",encoding="utf-8")
    args=inputs+[(checksum.name,checksum)]
    result=fields(invoke_report(worker,args,"tool","verify-sha256"))
    assert result["校验一致"] is True and result["匹配数"] == 1
    assert result["实际 SHA256"] == result["期望 SHA256"] == sha(data)

    prior=fields(invoke_report(worker,inputs,"background","integrity-snapshot"))
    source.write_bytes(b"changed verification fixture")
    current=fields(invoke_report(worker,inputs,"background","integrity-snapshot"))
    assert prior["SHA256"] != current["SHA256"] == sha(source.read_bytes())
    mismatched=fields(invoke_report(worker,args,"tool","verify-sha256"))
    assert mismatched["校验一致"] is False and mismatched["不匹配数"] == 1

    checksum.write_text(sha(source.read_bytes()),encoding="utf-8")
    hash_only=fields(invoke_report(worker,args,"tool","verify-sha256"))
    assert hash_only["校验一致"] is True
    checksum.write_text(sha(data)+"  ../secret.txt\n",encoding="utf-8")
    invoke_report(worker,args,"tool","verify-sha256",expected=False)
    checksum.write_text(sha(data)+"  not-selected.txt\n",encoding="utf-8")
    invoke_report(worker,args,"tool","verify-sha256",expected=False)
    checksum.write_text(sha(data)+"  "+source.name+"\n",encoding="utf-8")
    invoke_report(worker,inputs,"tool","verify-sha256",expected=False)
    invoke_report(worker,args+[(source.name,second)],"tool","verify-sha256",expected=False)
    print("Integrity: real binary SHA256, 2-file batch, empty file, matching/mismatching checksum, repeat background snapshot, path/unselected/duplicate rejection")
    return 13
