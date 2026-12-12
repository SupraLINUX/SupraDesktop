//! Private GLES comparison input and the existing f64 Gaussian reference.
use std::{fs,io,path::Path};
use supra_glass::blur::{gaussian,gaussian_kernel};
const W:usize=96;
const H:usize=32;
pub fn write(out:&Path)->io::Result<()>{
    fs::create_dir_all(out)?;
    for kind in 0..4 {
        let planes:[Vec<f64>;3]=std::array::from_fn(|c|(0..W*H).map(|i|{
            let (x,y)=(i%W,i/W);
            let value=match kind{
                0=>[37,117,211][c],
                1=>if x==W/2+c&&y==H/2{255}else{0},
                2=>if (x+c*3)/8%2==0{21}else{231},
                _=>(x*17+y*31+c*53)%256,
            };
            value as f64/255.0
        }).collect());
        for sigma in [0,1,4,12]{
            let stem=format!("case-{kind}-{sigma}");
            let weights=gaussian_kernel(f64::from(sigma)).map_err(|e|io::Error::other(format!("{e:?}")))?;
            let reference:[Vec<f64>;3]=std::array::from_fn(|c|gaussian(&planes[c],W,H,f64::from(sigma)).expect("bounded fixture"));
            let mut input=(weights.len() as u32).to_le_bytes().to_vec();
            for w in weights {input.extend_from_slice(&(w as f32).to_le_bytes());}
            let mut expected=Vec::with_capacity(W*H*3*8);
            for i in 0..W*H{
                for c in 0..3{
                    input.extend_from_slice(&(planes[c][i] as f32).to_le_bytes());
                    expected.extend_from_slice(&reference[c][i].to_le_bytes());
                }
                input.extend_from_slice(&1.0f32.to_le_bytes());
            }
            fs::write(out.join(format!("{stem}.bin")),input)?;
            fs::write(out.join(format!("{stem}.f64")),expected)?;
        }
    }
    Ok(())
}
