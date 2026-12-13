//! Private f64 optical reference with synthetic (not calibrated) materials.
use std::{fs,io,path::Path};
use supra_glass::{blur::{gaussian,gaussian_kernel},material::Material};
use supra_geometry::{Corner,RoundedRect};
const W:usize=96;
const H:usize=32;
fn sample(plane:&[f64],x:f64,y:f64)->f64{
    let x=x.clamp(0.0,(W-1) as f64);let y=y.clamp(0.0,(H-1) as f64);
    let (i,j)=(x.floor() as usize,y.floor() as usize);
    let (k,l)=((i+1).min(W-1),(j+1).min(H-1));
    let a=plane[j*W+i]*(1.0-x.fract())+plane[j*W+k]*x.fract();
    let b=plane[l*W+i]*(1.0-x.fract())+plane[l*W+k]*x.fract();
    (a*(1.0-y.fract())+b*y.fract()).clamp(0.0,1.0)
}
fn plane_bytes(input:&mut Vec<u8>,planes:&[Vec<f64>;3]){
    for i in 0..W*H{
        for p in planes{input.extend_from_slice(&(p[i] as f32).to_le_bytes());}
        input.extend_from_slice(&1.0f32.to_le_bytes());
    }
}
pub fn write(out:&Path)->io::Result<()>{
    fs::create_dir_all(out)?;
    for kind in 0..2{
        let original:[Vec<f64>;3]=std::array::from_fn(|c|(0..W*H).map(|i|{
            let (x,y)=(i%W,i/W);
            if kind==0{((x*17+y*31+c*53)%256) as f64/255.0}
            else if (x/5+y/4+c)%2==0{0.08}else{0.92}
        }).collect());
        for variant in 0..4{
            write_case(out,&format!("material-{kind}-{variant}"),&original,variant)?;
        }
    }
    Ok(())
}


fn write_case(out:&Path,stem:&str,original:&[Vec<f64>;3],variant:usize)->io::Result<()>{
    let (band,depth,slope,indices,tint,weight,reflection)=match variant{
        0=>(8.0,0.0,0.0,[1.0;3],[0.0;3],0.0,[0.0;3]),
        1=>(8.0,6.0,1.0,[1.5;3],[0.8;3],0.08,[0.9;3]),
        2=>(8.0,9.0,1.5,[1.44,1.5,1.56],[0.12,0.3,0.6],0.18,[0.9,0.8,0.7]),
        _=>(6.0,14.0,2.0,[1.2,1.6,2.0],[0.65,0.25,0.1],0.3,[0.2,0.6,0.9]),
    };
    let sigma=if variant==0{0.0}else{2.0};
    let filtered:[Vec<f64>;3]=std::array::from_fn(|c|gaussian(&original[c],W,H,sigma).expect("fixture"));
    let material=Material::new(band,depth,slope,indices,tint,weight).expect("fixture");
    let shape=RoundedRect::new(64.0,26.0,9.0,Corner::BezierG2).expect("shape");
    let mut raw=Vec::new();
    for value in [band,depth,slope,weight,indices[0],indices[1],indices[2],
        tint[0],tint[1],tint[2],reflection[0],reflection[1],reflection[2]]{
        raw.extend_from_slice(&(value as f32).to_le_bytes());
    }
    plane_bytes(&mut raw,original);plane_bytes(&mut raw,&filtered);
    let mut expected=Vec::new();
    for i in 0..W*H{
        let (x,y)=((i%W) as f64,(i/W) as f64);
        let lx=x-if variant==3{-7.0}else{16.0};
        let ly=y-3.0;
        let coverage=shape.coverage(lx,ly,1.0);
        let origin=std::array::from_fn(|c|original[c][i]);
        let (distance,normal)=if coverage>0.0{
            let b=shape.boundary(lx+0.5,ly+0.5).expect("boundary");
            (b.signed_distance,b.normal)
        }else{(0.0,[1.0,0.0])};
        for value in [distance,normal[0],normal[1],coverage]{
            raw.extend_from_slice(&(value as f32).to_le_bytes());
        }
        let rgb=material.compose(distance,normal,coverage,origin,reflection,
            |offset|std::array::from_fn(|c|sample(&filtered[c],x+offset[0],y+offset[1]))).expect("reference");
        for value in rgb{expected.extend_from_slice(&value.to_le_bytes());}
    }
    // Integrated worker receives weights, parameters, original and geometry only.
    // The CPU-filtered texture remains exclusively in the older reference fixture.
    let weights=gaussian_kernel(sigma).expect("kernel");
    let mut pipeline=Vec::new();
    pipeline.extend_from_slice(&(weights.len() as u32).to_le_bytes());
    for weight in weights {pipeline.extend_from_slice(&(weight as f32).to_le_bytes());}
    let header=13*4;
    let plane=W*H*4*4;
    pipeline.extend_from_slice(&raw[..header+plane]);
    pipeline.extend_from_slice(&raw[header+2*plane..]);
    fs::write(out.join(format!("{stem}.pipeline.bin")),pipeline)?;
    fs::write(out.join(format!("{stem}.bin")),raw)?;
    fs::write(out.join(format!("{stem}.f64")),expected)?;
    Ok(())
}

/// Live lab input is the opaque canonical scene, not a generated backdrop.
pub fn write_live(input:&Path,out:&Path,number:usize)->io::Result<()>{
    let data=fs::read(input)?;
    if !(1..=8).contains(&number)||data.len()!=W*H*4||data.chunks_exact(4).any(|p|p[3]!=255){
        return Err(io::Error::other("invalid live optical frame"));
    }
    let original=std::array::from_fn(|c|data.chunks_exact(4).map(|p|{
        let x=f64::from(p[c])/255.0;
        if x<=0.04045{x/12.92}else{((x+0.055)/1.055).powf(2.4)}
    }).collect::<Vec<_>>());
    // The final fully retired scene remains black; no orphan optical pane.
    if number==8 && data.chunks_exact(4).any(|p|p[..3]!=[0,0,0]){
        return Err(io::Error::other("expected retired scene"));
    }
    write_case(out,&format!("live-optical-{number}"),&original,if number==8{0}else{2})
}
