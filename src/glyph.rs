// Small line icons share a 16-point grid, independent of installed fonts.
use super::*;

#[derive(Copy,Clone,Debug,PartialEq,Eq)]
pub enum Icon {
    Start,Search,Cpu,Ram,Clock,Language,Network,Bluetooth,Audio,Muted,
    Power,Quick,Tray,Settings,
}

pub fn draw(p:&Painter,center:Pos2,icon:Icon,color:Color32) {
    use Icon::*;
    let at=|x:f32,y:f32|center+vec2(x,y);
    let stroke=Stroke::new(1.55_f32,color);
    let line=|a,b| { p.line_segment([a,b],stroke); };
    let ring=|pos,r| { p.circle_stroke(pos,r,stroke); };
    let rect=|pos,w,h| { p.rect_stroke(Rect::from_center_size(pos,vec2(w,h)),2.,stroke,StrokeKind::Middle); };
    let dot=|pos,r| { p.circle_filled(pos,r,color); };
    let path=|pts:&[(f32,f32)]| {
        p.add(Shape::line(pts.iter().map(|&(x,y)|at(x,y)).collect(),stroke));
    };
    match icon {
        Start=>for x in [-3.8,3.8] {
            for y in [-3.8,3.8] {
                p.rect_filled(Rect::from_center_size(at(x,y),Vec2::splat(6.1)),1.5,color);
            }
        },
        Search=>{ ring(at(-1.6,-1.6),5.); line(at(2.,2.),at(6.5,6.5)); }
        Cpu=>{
            rect(center,10.,10.);
            rect(center,4.,4.);
            for i in [-2.5,2.5] { for k in [-1.,1.] {
                line(at(i,k*5.),at(i,k*7.5));
                line(at(k*5.,i),at(k*7.5,i));
            }}
        }
        Ram=>{
            rect(at(0.,-1.),14.,9.);
            for x in [-4.,0.,4.] {
                line(at(x,-3.),at(x,1.));
                line(at(x,4.),at(x,6.));
            }
        }
        Clock=>{ ring(center,6.6); path(&[(0.,-4.),(0.,0.),(3.,2.)]); }
        Language=>{
            ring(center,6.8); line(at(-6.,0.),at(6.,0.));
            for k in [-1.,1.] { path(&[(0.,-6.),(k*2.4,-3.),(k*2.4,3.),(0.,6.)]); }
        }
        Network=>{
            for r in [6.,10.] {
                let pts=(0..=16).map(|i| {
                    let a=(i as f32-8.)*0.105;
                    at(a.sin()*r,5.-a.cos()*r)
                }).collect();
                p.add(Shape::line(pts,stroke));
            }
            dot(at(0.,5.),1.5);
        }
        Bluetooth=>path(&[(-5.,-4.),(4.,3.5),(0.,7.),(0.,-7.),(4.,-3.5),(-5.,4.)]),
        Audio|Muted=>{
            path(&[(-1.,-6.),(-5.,-2.5),(-7.,-2.5),(-7.,2.5),(-5.,2.5),(-1.,6.),(-1.,-6.)]);
            if icon==Muted {
                line(at(2.,-2.),at(7.,3.)); line(at(2.,3.),at(7.,-2.));
            } else {
                path(&[(2.,-2.5),(3.,0.),(2.,2.5)]);
                path(&[(5.,-5.),(6.5,-2.),(6.5,2.),(5.,5.)]);
            }
        }
        Power=>{ rect(at(-1.,0.),12.,9.);line(at(7.,-2.),at(7.,2.));line(at(-4.,0.),at(1.,0.)); }
        Quick=>for (x,y) in [(-2.5,-3.5),(2.5,3.5)] {
            line(at(-7.,y),at(x-2.,y));ring(at(x,y),2.);line(at(x+2.,y),at(7.,y));
        },
        Tray=>path(&[(-5.5,2.),(0.,-3.),(5.5,2.)]),
        Settings=>{
            ring(center,5.4);ring(center,2.);
            for k in 0..8 {
                let a=k as f32*std::f32::consts::FRAC_PI_4;
                let v=vec2(a.cos(),a.sin());
                p.line_segment([center+v*5.,center+v*7.6],Stroke::new(2.4_f32,color));
            }
        }
    }
}
