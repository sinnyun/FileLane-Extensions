use filelane_extension_sdk::{run_extension, Report, ReportRequest, Request};
use serde_json::Value;
use std::io::{Cursor, ErrorKind};
use symphonia::core::{
    audio::SampleBuffer,
    codecs::DecoderOptions,
    errors::Error as DecodeError,
    formats::FormatOptions,
    io::{MediaSourceStream, MediaSourceStreamOptions},
    meta::MetadataOptions,
    probe::Hint,
};
use tiny_skia::{Color, Paint, Pixmap, Rect, Transform};

const LIMIT: u64 = 48 * 1024 * 1024;

struct Audio {
    rate: u32,
    channels: usize,
    frames: u64,
    bits: Option<u32>,
    peak: f64,
    rms: f64,
    envelope: Vec<(f32,f32)>,
}

fn decode(bytes: Vec<u8>, columns: usize) -> Result<Audio,String> {
    if bytes.len()<12 || &bytes[..4]!=b"RIFF" || &bytes[8..12]!=b"WAVE" {
        return Err("仅支持 RIFF/WAVE PCM 音频".into());
    }
    let media = MediaSourceStream::new(Box::new(Cursor::new(bytes)),MediaSourceStreamOptions::default());
    let mut hint=Hint::new();
    hint.with_extension("wav");
    let probed = symphonia::default::get_probe().format(
        &hint,media,&FormatOptions::default(),&MetadataOptions::default()
    ).map_err(|e|format!("解析 WAV 失败：{e}"))?;
    let mut format=probed.format;
    let track=format.default_track().ok_or("WAV 中不存在音频轨道")?;
    let track_id=track.id;
    let params=track.codec_params.clone();
    let rate=params.sample_rate.ok_or("WAV 无采样率")?;
    let channels=params.channels.ok_or("WAV 无声道信息")?.count();
    let declared=params.n_frames.ok_or("WAV 无有效采样帧数")?;
    if !(1..=384000).contains(&rate) || !(1..=16).contains(&channels) || declared==0 || declared>LIMIT {
        return Err("WAV 采样率、声道或帧数超限".into());
    }
    let mut decoder=symphonia::default::get_codecs().make(&params,&DecoderOptions::default())
        .map_err(|e|format!("不支持该 WAV 编码：{e}"))?;
    let mut envelope=vec![(0.0f32,0.0f32);columns];
    let mut frames=0u64;
    let mut peak=0.0f64;
    let mut sum_squares=0.0f64;
    loop {
        let packet=match format.next_packet() {
            Ok(packet)=>packet,
            Err(DecodeError::IoError(e)) if e.kind()==ErrorKind::UnexpectedEof=>break,
            Err(e)=>return Err(format!("读取 WAV 失败：{e}")),
        };
        if packet.track_id()!=track_id {continue;}
        let audio=decoder.decode(&packet).map_err(|e|format!("解码 WAV 失败：{e}"))?;
        if audio.capacity()>1_048_576 || audio.spec().rate != rate || audio.spec().channels.count()!=channels {
            return Err("WAV 解码块或音频参数不一致".into());
        }
        let mut samples=SampleBuffer::<f32>::new(audio.capacity() as u64,*audio.spec());
        samples.copy_interleaved_ref(audio);
        for frame in samples.samples().chunks_exact(channels) {
            if frames>=declared {return Err("WAV 实际帧数超过文件声明".into());}
            let bucket=if columns==0 {0} else {((frames as u128*columns as u128)/declared as u128) as usize};
            for &value in frame {
                if !value.is_finite() {return Err("WAV 包含非有限音频采样值".into());}
                peak=peak.max(value.abs() as f64);
                sum_squares+=(value as f64)*(value as f64);
                if columns!=0 {
                    let bin=&mut envelope[bucket.min(columns-1)];
                    bin.0=bin.0.min(value);
                    bin.1=bin.1.max(value);
                }
            }
            frames+=1;
        }
    }
    if frames!=declared {return Err(format!("WAV 数据截断：期望 {declared} 帧，实际 {frames} 帧"));}
    let rms=(sum_squares/(frames as f64*channels as f64)).sqrt();
    Ok(Audio{rate,channels,frames,bits:params.bits_per_sample,peak,rms,envelope})
}
fn rect(pixmap:&mut Pixmap, paint:&Paint, x:f32,y:f32,w:f32,h:f32){
    if let Some(r)=Rect::from_xywh(x,y,w,h){pixmap.fill_rect(r,paint,Transform::identity(),None);}
}
fn render(req:&Request)->Result<Vec<u8>,String>{
    let (width,height,_)=req.fit(1000.0,360.0,true)?;
    let audio=decode(req.source()?,width as usize)?;
    let mut image=Pixmap::new(width,height).ok_or("Cannot allocate waveform image")?;
    image.fill(Color::from_rgba8(24,34,49,255));
    let mid=(height as f32-1.0)/2.0;
    let span=(height as f32*0.43).max(0.5);
    let mut paint=Paint::default();
    paint.set_color_rgba8(72,91,108,255);
    rect(&mut image,&paint,0.0,mid,width as f32,1.0);
    for (x,(low,high)) in audio.envelope.into_iter().enumerate(){
        let top=(mid-high.clamp(-1.0,1.0)*span).clamp(0.0,height as f32-1.0);
        let bottom=(mid-low.clamp(-1.0,1.0)*span).clamp(0.0,height as f32-1.0);
        if high.abs().max(low.abs())>0.98 {
            paint.set_color_rgba8(255,177,72,255);
        }else{
            paint.set_color_rgba8(66,213,199,255);
        }
        rect(&mut image,&paint,x as f32,top,1.0,(bottom-top).max(1.0));
    }
    image.encode_png().map_err(|e|e.to_string())
}
fn round(number:f64)->f64{(number*1000.0).round()/1000.0}
fn dbfs(level:f64)->Value{
    if level>0.0 {Value::from(round(20.0*level.log10()))} else {Value::Null}
}
fn report(req:&ReportRequest)->Result<Report,String>{
    let explanation=match(req.operation.as_str(),req.capability_id.as_str()){
        ("inspector","audio-metadata")=>"WAV 音频实际解码信息",
        ("tool","audio-levels")=>"真实 PCM 峰值与 RMS/dBFS（不是 LUFS 响度标准）",
        _=>return Err("未声明的 WAV 报告能力".into()),
    };
    if req.inputs.len()>8 || req.inputs.iter().map(|i|i.size_bytes).sum::<u64>()>LIMIT*2{
        return Err("音频报告单次最多 8 个 WAV、合计 96 MiB".into());
    }
    let mut report=Report::new(explanation);
    let multiple=req.inputs.len()>1;
    for (index,input) in req.inputs.iter().enumerate(){
        if input.extension()!="wav"{return Err("音频报告仅支持 .wav".into());}
        let audio=decode(input.source(LIMIT)?,0)?;
        let label=|name: &str|if multiple{format!("[{}] {} · {}",index+1,input.short_name(),name)}else{name.to_string()};
        report.push(label("文件名"),input.file_name.clone());
        report.push(label("音频格式"),"RIFF/WAVE PCM");
        report.measure(label("采样率"),audio.rate,"Hz");
        report.push(label("声道数"),audio.channels as u64);
        report.push(label("总采样帧"),audio.frames);
        report.measure(label("时长"),round(audio.frames as f64/audio.rate as f64),"s");
        report.measure(label("位深"),audio.bits.map(Value::from).unwrap_or(Value::Null),"bit");
        report.measure(label("峰值"),dbfs(audio.peak),"dBFS");
        report.measure(label("RMS"),dbfs(audio.rms),"dBFS");
    }
    Ok(report)
}
fn main(){run_extension(render,report);}
