using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Text;
using System.IO;
using System.Reflection;
using System.Runtime.InteropServices;
using System.Windows.Forms;

class Glass : Form {
    protected static Stream Asset(string name) {return Assembly.GetExecutingAssembly().GetManifestResourceStream(name);}
    protected static Image Photo(string name) {
        using(var s=Asset(name)) using(var src=Image.FromStream(s))return new Bitmap(src);
    }
    protected Image mark=Photo("star"), scene, frost;
    readonly PrivateFontCollection sans=new PrivateFontCollection(), serif=new PrivateFontCollection();
    static void FontData(PrivateFontCollection family,string key){
        using(var stream=Asset(key)) {
            var data=new byte[stream.Length];new BinaryReader(stream).Read(data,0,data.Length);
            var ptr=Marshal.AllocCoTaskMem(data.Length);
            try{Marshal.Copy(data,0,ptr,data.Length);family.AddMemoryFont(ptr,data.Length);}
            finally{Marshal.FreeCoTaskMem(ptr);}
        }
    }
    protected void BackgroundPhoto(string key){
        if(scene!=null){scene.Dispose();frost.Dispose();}
        scene=Photo(key);
        frost=new Bitmap(scene,42,25);
        Invalidate();
    }
    protected Glass(){
        DoubleBuffered=true;FormBorderStyle=FormBorderStyle.None;
        StartPosition=FormStartPosition.CenterScreen;KeyPreview=true;
        Icon=Icon.ExtractAssociatedIcon(Application.ExecutablePath);
        FontData(sans,"sans");FontData(serif,"serif");
    }
    protected static GraphicsPath Round(Rectangle r,int rad){
        int d=rad*2;var p=new GraphicsPath();
        p.AddArc(r.Left,r.Top,d,d,180,90);p.AddArc(r.Right-d,r.Top,d,d,270,90);
        p.AddArc(r.Right-d,r.Bottom-d,d,d,0,90);p.AddArc(r.Left,r.Bottom-d,d,d,90,90);p.CloseFigure();return p;
    }
    protected static void Tile(Graphics g,Rectangle r,int rad,Color color,int rim){
        using(var path=Round(r,rad))using(var b=new SolidBrush(color))using(var pen=new Pen(Color.FromArgb(rim,255,255,255))){
            g.FillPath(b,path);g.DrawPath(pen,path);
        }
    }
    protected void PanelGlass(Graphics g,Rectangle r,int rad,Rectangle canvas){
        var state=g.Save();
        using(var p=Round(r,rad)){
            g.SetClip(p);g.InterpolationMode=InterpolationMode.HighQualityBicubic;g.DrawImage(frost,canvas);
            using(var b=new LinearGradientBrush(r,Color.FromArgb(145,40,46,74),Color.FromArgb(204,5,20,38),70f))g.FillPath(b,p);
        }
        g.Restore(state);Tile(g,r,rad,Color.Transparent,128);
    }
    protected void LabelAt(Graphics g,string value,int x,int y,float size,Color color,bool display=false){
        var family=(display?serif:sans).Families[0];
        using(var font=new Font(family,size, family.IsStyleAvailable(FontStyle.Bold)?FontStyle.Bold:FontStyle.Regular,GraphicsUnit.Pixel))
        using(var b=new SolidBrush(color))g.DrawString(value,font,b,x,y,StringFormat.GenericTypographic);
    }
    protected static readonly Color White=Color.White,Mint=Color.FromArgb(148,248,218),Pale=Color.FromArgb(225,232,247);
    protected override void OnPaintBackground(PaintEventArgs e){}
    protected override void OnPaint(PaintEventArgs e){
        var g=e.Graphics;g.SmoothingMode=SmoothingMode.AntiAlias;g.TextRenderingHint=TextRenderingHint.AntiAliasGridFit;
        Render(g);
    }
    protected virtual void Render(Graphics g){}
    protected void Snapshot(string path){
        using(var bmp=new Bitmap(Width,Height)) {using(var g=Graphics.FromImage(bmp)) OnPaint(new PaintEventArgs(g,ClientRectangle));bmp.Save(path,System.Drawing.Imaging.ImageFormat.Png);}
    }
}
