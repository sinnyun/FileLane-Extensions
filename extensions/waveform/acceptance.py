from pathlib import Path
import shutil
import wave
import struct
import extensions as ext
from package_testkit import invoke, png, invoke_report, fields

SAMPLE = "sample.wav"

def test_worker(worker,work):
    original=ext.EXTENSIONS/"waveform"/SAMPLE
    source=work/"合成测试信号.wav"
    shutil.copyfile(original,source)
    thumb=work/"waveform-thumb.png"
    preview=work/"waveform-preview.png"
    invoke(worker,source,thumb,width=128,height=128)
    invoke(worker,source,preview,"preview",640,640)
    w,h,pixels=png(thumb)
    assert (w,h)==(128,46)
    assert png(preview)[:2]==(640,230)
    # Actual signal amplitude alternates every 2000/16000 frames. Loud bins visibly exceed quiet bins.
    green=(66,213,199)
    counts=[sum(pixels[y*w+x][:3]==green for y in range(h)) for x in range(w)]
    assert max(counts)>min(counts)*2 and max(counts)>6, counts
    assert sum(counts)>100 and len(set(pixels))>1

    report=fields(invoke_report(worker,[(source.name,source)],"inspector","audio-metadata"))
    assert report["采样率"]==8000 and report["声道数"]==2
    assert report["总采样帧"]==16000 and report["时长"]==2.0 and report["位深"]==16
    assert -8<report["峰值"]<-6 and -20<report["RMS"]<-9,report
    levels=fields(invoke_report(worker,[(source.name,source)],"tool","audio-levels"))
    assert levels["峰值"]==report["峰值"] and levels["RMS"]==report["RMS"]

    silent=work/"silence.wav"
    with wave.open(str(silent),"wb") as f:
        f.setnchannels(1); f.setsampwidth(2); f.setframerate(8000); f.writeframes(b"\0"*16000)
    silence=fields(invoke_report(worker,[(silent.name,silent)],"inspector","audio-metadata"))
    assert silence["时长"]==1.0 and silence["峰值"] is None and silence["RMS"] is None
    invoke(worker,silent,work/"silent.png",width=64,height=64)

    malformed=work/"malformed.wav"
    malformed.write_bytes(b"WAV invalid")
    absent=work/"malformed.png"
    invoke(worker,malformed,absent,expected=False)
    assert not absent.exists()
    invoke_report(worker,[(malformed.name,malformed)],"inspector","audio-metadata",expected=False)
    truncated=work/"truncated.wav"
    truncated.write_bytes(source.read_bytes()[:-1000])
    invoke_report(worker,[(truncated.name,truncated)],"inspector","audio-metadata",expected=False)
    print("WAV: true sample waveform 128x46/640x230, alternating signal pixel evidence, rate/channels/bitdepth/time/levels, silence and truncated invalid input")
    return 9
