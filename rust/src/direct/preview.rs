//! Coverage for the shared frame buffer before upload to egui.
#[cfg(test)]
#[test]
fn only_repairs_thin_green_columns(){
    let mut data=vec![0x503020;256*512];
    for row in data.chunks_exact_mut(256){row[..4].fill(0x008700);row[255]=0x00aa00;}
    super::video::repair_edges(&mut data,256,512);
    assert!(data.iter().all(|&p|p==0x503020));
    data.fill(0x008700);
    for row in data.chunks_exact_mut(256){row[10]=0xabcdef;}
    let original=data.clone();
    super::video::repair_edges(&mut data,256,512);
    assert_eq!(data,original);
}
