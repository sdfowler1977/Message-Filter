package local.filter;

import static local.filter.Core.*;
import android.app.*;
import android.content.*;
import android.database.*;
import android.net.Uri;
import android.os.ParcelFileDescriptor;
import android.provider.OpenableColumns;
import android.telephony.SmsManager;
import java.io.*;
import java.util.*;
import org.json.*;

// Private PDU storage. Only Android receives the write URI. Viewers get a
// single extracted part, never the enclosing message or the SMS database.
public final class MediaFiles extends ContentProvider {
  static File file(Context c,String name)throws FileNotFoundException{
    if(name==null||!name.matches("[0-9]{1,19}\\.(pdu|tmp|send|att|[0-9]{1,3})"))throw new FileNotFoundException();
    File dir=new File(c.getFilesDir(),"media");dir.mkdirs();
    return new File(dir,name);
  }
  static Uri uri(Context c,String name){
    return new Uri.Builder().scheme("content").authority(c.getPackageName()+".media").appendPath(name).build();
  }
  public boolean onCreate(){return true;}
  public Cursor query(Uri u,String[] columns,String where,String[] args,String sort){
    try{
      File f=file(getContext(),u.getLastPathSegment());
      if(columns==null)columns=new String[]{OpenableColumns.DISPLAY_NAME,OpenableColumns.SIZE};
      MatrixCursor out=new MatrixCursor(columns);MatrixCursor.RowBuilder row=out.newRow();
      for(String col:columns)row.add(OpenableColumns.DISPLAY_NAME.equals(col)?f.getName():OpenableColumns.SIZE.equals(col)?Long.valueOf(f.length()):null);
      return out;
    }catch(Exception e){return null;}
  }
  public String getType(Uri u){return "application/octet-stream";}
  public Uri insert(Uri u,ContentValues values){throw new UnsupportedOperationException();}
  public int delete(Uri u,String w,String[] a){throw new UnsupportedOperationException();}
  public int update(Uri u,ContentValues v,String w,String[] a){throw new UnsupportedOperationException();}
  public ParcelFileDescriptor openFile(Uri u,String mode)throws FileNotFoundException{
    String name=u.getLastPathSegment();
    File target=file(getContext(),name);
    if(name.endsWith(".tmp")&&mode.contains("w"))return ParcelFileDescriptor.open(target,ParcelFileDescriptor.MODE_CREATE|ParcelFileDescriptor.MODE_TRUNCATE|ParcelFileDescriptor.MODE_WRITE_ONLY);
    if(!mode.equals("r")||name.endsWith(".tmp")||name.endsWith(".pdu")||name.endsWith(".att"))throw new FileNotFoundException();
    return ParcelFileDescriptor.open(target,ParcelFileDescriptor.MODE_READ_ONLY);
  }
  static void retrieve(Context c,long stamp)throws Exception{
    if(!Delivery.primary(c))throw new IOException("Select Spam Denied as default SMS app first");
    try(Cursor r=db.rawQuery("SELECT pdu,subscription FROM media WHERE stamp=?",new String[]{Long.toString(stamp)})){
      if(!r.moveToFirst())throw new IOException("Notification missing");
      String parsed=mms(r.getBlob(0));
      if("null".equals(parsed))throw new IOException("Unsupported carrier notification");
      String url=new JSONObject(parsed).getString("location");
      int sub=r.getInt(1);
      SmsManager mgr=sub>=0?SmsManager.getSmsManagerForSubscriptionId(sub):SmsManager.getDefault();
      Uri output=uri(c,stamp+".tmp");
      Intent result=new Intent(c,Received.class).setData(output).putExtra("stamp",stamp);
      mgr.downloadMultimediaMessage(c,url,output,null,PendingIntent.getBroadcast(c,0,result,PendingIntent.FLAG_IMMUTABLE|PendingIntent.FLAG_ONE_SHOT));
    }
  }
  static JSONArray parts(Context c,long stamp)throws Exception{
    File f=file(c,stamp+".pdu");
    if(f.length()>16777216L)throw new IOException("MMS exceeds the viewer size limit");
    byte[] bytes=new byte[(int)f.length()];
    try(DataInputStream in=new DataInputStream(new FileInputStream(f))){in.readFully(bytes);}
    String raw=mms(bytes);
    if("null".equals(raw))throw new IOException("Unsupported or incomplete MMS");
    JSONArray list=new JSONObject(raw).getJSONArray("parts");
    for(int i=0;i<list.length();i++){
      JSONArray part=list.getJSONArray(i);
      if(!part.getString(0).equals("text/plain")){
        try(FileOutputStream out=new FileOutputStream(file(c,stamp+"."+i))){
          out.write(bytes,part.getInt(1),part.getInt(2));
        }
      }
    }
    return list;
  }
  public static final class Received extends BroadcastReceiver {
    public void onReceive(Context c,Intent in){
      int code=getResultCode();long stamp=in.getLongExtra("stamp",0);
      PendingResult result=goAsync();
      io.execute(()->{
        try{
          init(c);File tmp=file(c,stamp+".tmp");
          if(code!=Activity.RESULT_OK||!tmp.renameTo(file(c,stamp+".pdu")))throw new IOException("MMS download failed ("+code+")");
          parts(c,stamp);
          p.edit().putString("mms"+stamp,"Ready").apply();
        }catch(Exception e){p.edit().putString("mms"+stamp,"Download or format error").apply();error(c,e);}
        finally{Core.refresh(c);result.finish();}
      });
    }
  }
}
