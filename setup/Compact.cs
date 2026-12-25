using System;
using System.IO;
using System.Drawing;
using System.Windows.Forms;
using System.Diagnostics;
using System.Runtime.InteropServices;
using System.Collections.Generic;
using System.Threading;

class Compact:Glass{
    [DllImport("user32.dll")]static extern bool SetForegroundWindow(IntPtr w);
    [DllImport("user32.dll")]static extern bool ShowWindowAsync(IntPtr w,int how);
    [DllImport("user32.dll")]static extern bool IsIconic(IntPtr w);
    [DllImport("user32.dll")]static extern bool IsWindowVisible(IntPtr w);
#if LEGACY
    const string Edition="Legacy";
#else
    const string Edition="Lite";
#endif
    readonly string folder=Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData),"TishteDesktop");
    int index;
    readonly List<string> apps=new List<string>();
    readonly List<Icon> icons=new List<Icon>();
    readonly System.Windows.Forms.Timer timer=new System.Windows.Forms.Timer();
    Compact(){
        Text="Тиште · "+Edition;StartPosition=FormStartPosition.Manual;Bounds=Screen.PrimaryScreen.WorkingArea;
        string file=Path.Combine(folder,"compact.txt");
        if(File.Exists(file))int.TryParse(File.ReadAllText(file),out index);
        Change(0);
        foreach(var dir in new[]{Environment.SpecialFolder.DesktopDirectory,Environment.SpecialFolder.CommonDesktopDirectory,Environment.SpecialFolder.Programs,Environment.SpecialFolder.CommonPrograms}){
            string path=Environment.GetFolderPath(dir);
            if(!Directory.Exists(path))continue;
            foreach(var p in Directory.GetFiles(path,"*.lnk")){
                if(apps.Count>=Math.Max(2,(Width-360)/58))break;
                try{Icon icon=Icon.ExtractAssociatedIcon(p);if(icon!=null){apps.Add(p);icons.Add(icon);}}catch(ArgumentException){}
            }
        }
        timer.Interval=15000;timer.Tick+=(s,e)=>Invalidate(new Rectangle(Width-260,0,260,110));timer.Start();
    }
    void Change(int delta){
        index=(Math.Max(0,index)%50+50+delta)%50;BackgroundPhoto("wall"+index);
        if(delta!=0){Directory.CreateDirectory(folder);File.WriteAllText(Path.Combine(folder,"compact.txt"),index.ToString());}
    }
    void WindowsMenu(){
        var menu=new ContextMenuStrip();
        foreach(var proc in Process.GetProcesses()){
            using(proc)try{
                var hwnd=proc.MainWindowHandle;
                if(hwnd==IntPtr.Zero||hwnd==Handle||!IsWindowVisible(hwnd)||proc.MainWindowTitle=="")continue;
                menu.Items.Add(proc.MainWindowTitle,null,(s,e)=>{if(IsIconic(hwnd))ShowWindowAsync(hwnd,9);SetForegroundWindow(hwnd);});
            }catch(InvalidOperationException){}
        }
        if(menu.Items.Count==0)menu.Items.Add("Нет открытых окон").Enabled=false;
        menu.Closed+=(s,e)=>menu.Dispose();menu.Show(this,new Point(Width-180,Height-100),ToolStripDropDownDirection.AboveRight);
    }
    protected override void Render(Graphics g){
        var r=ClientRectangle;
        float z=Math.Max((float)Width/scene.Width,(float)Height/scene.Height);
        var fit=new Rectangle((int)(Width-scene.Width*z)/2,(int)(Height-scene.Height*z)/2,(int)Math.Ceiling(scene.Width*z),(int)Math.Ceiling(scene.Height*z));
        g.DrawImage(scene,fit);
        var bar=new Rectangle(24,Height-94,Width-48,70);
#if LEGACY
        Tile(g,bar,25,Color.FromArgb(215,20,35,52),150);
#else
        PanelGlass(g,bar,28,fit);
#endif
        g.DrawImage(mark,40,Height-81,44,44);
        LabelAt(g,"Тиште  /  "+Edition,98,Height-72,18,White,true);
        for(int i=0;i<icons.Count;i++)g.DrawIcon(icons[i],new Rectangle(240+58*i,Height-77,36,36));
        LabelAt(g,"Окна",Width-115,Height-72,18,White);
        PanelGlass(g,new Rectangle(Width-220,20,195,54),24,fit);
        LabelAt(g,DateTime.Now.ToString("HH:mm"),Width-198,34,20,White);
        LabelAt(g,"–      ×",Width-111,31,22,White);
        PanelGlass(g,new Rectangle(24,20,168,54),24,fit);
        LabelAt(g,"‹   "+(index+1).ToString("00")+" / 50    ›",46,33,21,White);
    }
    protected override void OnMouseClick(MouseEventArgs e){
        if(e.Y>=20&&e.Y<=74){
            if(e.X>=Width-70&&e.X<Width-24)Close();
            else if(e.X>=Width-126&&e.X<Width-70)WindowState=FormWindowState.Minimized;
            else if(e.X>=24&&e.X<192)Change(e.X<105?-1:1);
        }else if(e.Y>Height-94&&e.Y<Height-24){
            if(e.X>Width-150){WindowsMenu();return;}
            try{
                if(e.X<225)Process.Start("explorer.exe");
                else if((e.X-225)/58<apps.Count)Process.Start(apps[(e.X-225)/58]);
            }catch(System.ComponentModel.Win32Exception){}
        }
    }
    protected override void OnKeyDown(KeyEventArgs e){
        if(e.KeyCode==Keys.Escape)WindowState=FormWindowState.Minimized;
        if(e.KeyCode==Keys.F6)Change(e.Shift?-1:1);
        if(e.KeyCode==Keys.F4&&!e.Alt)WindowsMenu();
    }
    [STAThread] static int Main(string[] args){
        if(args.Length==1&&args[0]=="--check"){
            for(int i=0;i<50;i++)using(var im=Photo("wall"+i))if(im.Width<1000)return 1;
            return 0;
        }
        bool first;
        using(var m=new Mutex(true,@"Local\Tishte.Compact",out first)){
            if(!first)return 0;
            Application.EnableVisualStyles();
            using(var form=new Compact()){
                if(args.Length==1&&args[0]=="--preview")form.Snapshot(Path.Combine(Application.StartupPath,Edition+".png"));
                else Application.Run(form);
            }
        }
        return 0;
    }
}
