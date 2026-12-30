//! History is local to one resume. Never rewind the monotonic revision counter.
use crate::{document::Resume, timeutil::now_iso, Db, Error, Result};
use rusqlite::{params, OptionalExtension};
use serde_json::{json, Value};

impl Db {
    pub fn history_available(&self, id: &str) -> Result<(bool, bool)> {
        Ok(self.conn().query_row("SELECT EXISTS(SELECT 1 FROM resume_history WHERE resume_id=?1 AND stack='undo'), EXISTS(SELECT 1 FROM resume_history WHERE resume_id=?1 AND stack='redo')",[id], |r| Ok((r.get(0)?,r.get(1)?)))?)
    }
    pub fn navigate_history(&self, id: &str, expected: u64, redo: bool) -> Result<Resume> {
        self.with_immediate_tx(||{
        let current=self.resume(id)?;
        if current.revision!=expected{return Err(Error::Conflict("stale resume revision".into()));}
        let (pop,push)=if redo{("redo","undo")}else{("undo","redo")};
        let conn=self.conn();
        let (revision,label,document):(u64,String,String)=conn.query_row(
            "SELECT revision,label,document FROM resume_history WHERE resume_id=?1 AND stack=?2 ORDER BY revision DESC LIMIT 1",
            params![id,pop],|row|Ok((row.get(0)?,row.get(1)?,row.get(2)?))).optional()?
            .ok_or_else(||Error::InvalidParams(format!("nothing to {pop}")))?;
        conn.execute("DELETE FROM resume_history WHERE resume_id=?1 AND revision=?2",params![id,revision])?;
        conn.execute("INSERT INTO resume_history SELECT id,revision,?2,label,document FROM resume WHERE id=?1",params![id,push])?;
        conn.execute("UPDATE resume SET revision=revision+1,updated_at=?2,label=?3,document=?4 WHERE id=?1",params![id,now_iso(),label,document])?;
        self.resume(id)
    })
    }

    pub fn resume_list(&self) -> Result<Vec<Value>> {
        let mut stmt=self.conn().prepare("SELECT id,label,revision,created_at,updated_at FROM resume ORDER BY updated_at DESC,id")?;
        let rows=stmt.query_map([],|r|Ok(json!({"resume_id":r.get::<_,String>(0)?,"label":r.get::<_,String>(1)?,
        "revision":r.get::<_,u64>(2)?,"created_at":r.get::<_,String>(3)?,"updated_at":r.get::<_,String>(4)?})))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn resume_exports(&self, id: &str) -> Result<Vec<Value>> {
        self.resume(id)?;
        let mut stmt=self.conn().prepare("SELECT id,revision,format,path,sha256,created_at FROM export_receipt WHERE resume_id=?1 ORDER BY created_at DESC,rowid DESC")?;
        let rows=stmt.query_map([id],|r|Ok(json!({"resume_id":id,"receipt_id":r.get::<_,String>(0)?,"revision":r.get::<_,u64>(1)?,
        "format":r.get::<_,String>(2)?,"path":r.get::<_,String>(3)?,"sha256":r.get::<_,String>(4)?,"created_at":r.get::<_,String>(5)?})))?;
        Ok(rows.collect::<rusqlite::Result<_>>()?)
    }
    pub fn delete_resume(&self, id: &str, expected: u64) -> Result<()> {
        if self.conn().execute(
            "DELETE FROM resume WHERE id=?1 AND revision=?2",
            params![id, expected],
        )? != 1
        {
            return Err(Error::Conflict("missing or stale resume".into()));
        }
        Ok(())
    }
}
