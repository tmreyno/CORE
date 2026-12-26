//! ntfs 0.4 resolves a record's initial position through the MFT runlist but
//! reads the record contiguously. When records exceed a cluster, supply the
//! exact on-disk bytes from the logical MFT stream to its normal fixup parser.
use super::*;
use ntfs::{Ntfs, NtfsFile, NtfsFileFlags};

struct RecordReader<'a, T> {
    disk: &'a mut T,
    at: u64,
    bytes: Vec<u8>,
}
impl<T: Read + Seek> Seek for RecordReader<'_, T> {
    fn seek(&mut self, pos: SeekFrom) -> std::io::Result<u64> {
        self.disk.seek(pos)
    }
}
impl<T: Read + Seek> Read for RecordReader<'_, T> {
    fn read(&mut self, out: &mut [u8]) -> std::io::Result<usize> {
        if out.len() == self.bytes.len() && self.disk.stream_position()? == self.at {
            out.copy_from_slice(&self.bytes);
            self.disk.seek(SeekFrom::Current(out.len() as i64))?;
            Ok(out.len())
        } else {
            self.disk.read(out)
        }
    }
}

pub(super) fn open<'n, T: Read + Seek>(
    fs: &'n Ntfs,
    disk: &mut T,
    id: u64,
) -> Result<NtfsFile<'n>, VfsError> {
    let invalid = |e: ntfs::NtfsError| VfsError::IoError(e.to_string());
    let file = if fs.file_record_size() <= fs.cluster_size() || id == 0 {
        fs.file(disk, id).map_err(invalid)?
    } else {
        let mft = fs.file(disk, 0).map_err(invalid)?;
        let item = mft
            .data(disk, "")
            .ok_or_else(|| VfsError::IoError("Missing MFT data".into()))?
            .map_err(invalid)?;
        let attr = item.to_attribute().map_err(invalid)?;
        let length = u64::from(fs.file_record_size());
        let offset = id
            .checked_mul(length)
            .filter(|&o| {
                o.checked_add(length)
                    .is_some_and(|end| end <= attr.value_length())
            })
            .ok_or_else(|| VfsError::IoError("Invalid MFT record range".into()))?;
        let mut stream = attr.value(disk).map_err(invalid)?;
        stream
            .seek(disk, SeekFrom::Start(offset))
            .map_err(invalid)?;
        let at = stream
            .data_position()
            .value()
            .ok_or_else(|| VfsError::IoError("Missing MFT position".into()))?
            .get();
        let mut bytes = vec![0; length as usize];
        stream.read_exact(disk, &mut bytes).map_err(invalid)?;
        fs.file(&mut RecordReader { disk, at, bytes }, id)
            .map_err(invalid)?
    };
    if !file.flags().contains(NtfsFileFlags::IN_USE) {
        return Err(VfsError::IoError(format!("Inactive NTFS record {id}")));
    }
    Ok(file)
}
