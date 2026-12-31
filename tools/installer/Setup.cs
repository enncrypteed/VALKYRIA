using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Globalization;
using System.IO;
using System.Linq;
using System.Reflection;
using System.Security.Cryptography;
using System.Text;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Input;
using System.Windows.Markup;
using System.Windows.Media;
using System.Windows.Media.Imaging;
using System.Windows.Automation;
using Microsoft.Win32;
using Pack = System.Collections.Generic.Dictionary<string, string>;

[assembly: AssemblyTitle("VALKYRIA Setup")]
[assembly: AssemblyProduct("VALKYRIA")]
[assembly: AssemblyCompany("VALKYRIA")]
[assembly: AssemblyVersion(BuildInfo.Version + ".0")]

internal sealed partial class Setup
{
    const string Key = @"HKEY_CURRENT_USER\Software\VALKYRIA\Installer";
    const string Launcher = "VALKYRIA Launcher.exe";
    enum Page { Welcome, Options, Reader, Installing, Complete, Error }
    readonly Window window;
    readonly Pack[] packs;
    readonly JavaScriptSerializer json = new JavaScriptSerializer();
    string installed;
    Pack labels;
    string destination;
    Page page;
    bool reboot;

    static Stream Resource(string name)
    {
        return Assembly.GetExecutingAssembly().GetManifestResourceStream(name);
    }

    static string Read(string name)
    {
        using (var stream = new StreamReader(Resource(name), Encoding.UTF8)) return stream.ReadToEnd();
    }

    T Get<T>(string name) where T : class { return (T)window.FindName(name); }
    Button Btn(string name) { return Get<Button>(name); }
    CheckBox Check(string name) { return Get<CheckBox>(name); }
    TextBlock Text(string name) { return Get<TextBlock>(name); }
    TextBox DirectoryBox { get { return Get<TextBox>("Folder"); } }
    void Show(string name, bool on) { Get<FrameworkElement>(name).Visibility = on ? Visibility.Visible : Visibility.Collapsed; }
    static string Existing(string key) { return Registry.GetValue(Key, key, null) as string; }

    Setup()
    {
        window = (Window)XamlReader.Parse(Read("window"));
        var fontRoot = new Uri("pack://application:,,,/");
        window.FontFamily = new FontFamily(fontRoot, "./text/#Manrope, Segoe UI");
        var heading = new FontFamily(fontRoot, "./heading/#Manrope, Segoe UI");
        foreach (var name in new[] {"FolderLabel", "ReaderTitle", "StatusText", "TitleText", "WelcomeLabel", "Next", "BrowseLabel", "Back"})
            System.Windows.Documents.TextElement.SetFontFamily(Get<FrameworkElement>(name), heading);
        packs = json.Deserialize<Pack[]>(Read("strings"));
        using (var stream = Resource("wing")) {
            var logo = BitmapFrame.Create(stream, BitmapCreateOptions.PreservePixelFormat, BitmapCacheOption.OnLoad);
            window.Icon = logo;
            foreach (var name in new[] {"Logo", "SmallLogo", "StatusLogo"}) Get<Image>(name).Source = logo;
        }
        // The launcher stores its white wordmark as a 320 x 64 alpha mask.
        var bgra = new byte[320 * 64 * 4];
        using (var mask = new BinaryReader(Resource("word"))) {
            for (int i = 0; i < bgra.Length; i += 4) {
                bgra[i] = bgra[i+1] = bgra[i+2] = 255;
                bgra[i+3] = mask.ReadByte();
            }
        }
        Get<Image>("Wordmark").Source = BitmapSource.Create(320, 64, 96, 96, PixelFormats.Bgra32, null, bgra, 1280);
#if PREVIEW
        installed = null;
#else
        installed = Existing("Location");
#endif
        installed = Directory.Exists(installed) ? installed.TrimEnd(Path.DirectorySeparatorChar) : null;
        DirectoryBox.Text = installed ?? Path.Combine(Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData), "Programs", "VALKYRIA");
        if (installed != null) {
            Check("Desktop").IsChecked = Registry.GetValue(Key, "DesktopLink", null) != null;
            Check("StartMenu").IsChecked = Registry.GetValue(Key, "StartLink", null) != null;
        }
        DirectoryBox.TextChanged += delegate { Validate(); };
        DirectoryBox.GotKeyboardFocus += delegate { DirectoryBox.SelectAll(); };
        Check("Agree").Checked += delegate { Validate(); };
        Check("Agree").Unchecked += delegate { Validate(); };
        Btn("Minimize").Click += delegate { window.WindowState = WindowState.Minimized; };
        Btn("Exit").Click += delegate { window.Close(); };
        window.Closing += (sender, e) => { if (page == Page.Installing) e.Cancel = true; };
        Get<Grid>("TitleBar").MouseLeftButtonDown += (sender, e) => {
            if (e.ButtonState == MouseButtonState.Pressed) window.DragMove();
        };
        Btn("Languages").Click += delegate {
            bool opening = !Get<Border>("Choices").IsVisible;
            Show("Choices", opening);
            if (opening) Get<StackPanel>("Items").Children[Array.IndexOf(packs, labels)].Focus();
        };
        window.PreviewMouseDown += delegate {
            if (!Get<Border>("Choices").IsMouseOver && !Btn("Languages").IsMouseOver) Show("Choices", false);
        };
        Btn("Browse").Click += delegate {
            string start = DirectoryBox.Text.Trim();
            if (!Directory.Exists(start)) start = installed ?? Environment.GetFolderPath(Environment.SpecialFolder.LocalApplicationData);
            string chosen;
            try { chosen = FolderPicker.Choose(window, labels["folder"], start); }
            catch (System.Runtime.InteropServices.COMException ex) {
                MessageBox.Show(window, ex.Message, labels["folder"], MessageBoxButton.OK, MessageBoxImage.Warning);
                return;
            }
            if (chosen == null) return;
            DirectoryBox.Text = SelectedFolder(chosen);
            DirectoryBox.Focus();
            DirectoryBox.Select(DirectoryBox.Text.Length, 0);
            DirectoryBox.ScrollToEnd();
        };
        Btn("Back").Click += delegate { Back(); };
        Btn("Next").Click += delegate { Next(); };
        Btn("Terms").Click += delegate { Document("terms"); };
        Btn("License").Click += delegate { Document("eula"); };
        Btn("Privacy").Click += delegate { Document("privacy"); };
        window.PreviewKeyDown += (sender, e) => {
            if (e.Key == System.Windows.Input.Key.Escape) { e.Handled = true; Back(); }
        };
        foreach (var p in packs) {
            var item = new Button { Content = p["name"], Height = 36, Padding = new Thickness(12, 0, 12, 0), HorizontalContentAlignment = HorizontalAlignment.Left };
            item.Background = Brushes.Transparent;
            item.BorderBrush = Brushes.Transparent;
            var code = p["code"];
            item.Click += delegate { SetLanguage(code); Btn("Languages").Focus(); };
            Get<StackPanel>("Items").Children.Add(item);
        }
        SetLanguage(CultureInfo.CurrentUICulture.TwoLetterISOLanguageName);
        Go(Page.Welcome);
    }

    void SetLanguage(string code)
    {
        labels = packs.FirstOrDefault(p => p["code"] == code) ?? packs.First(p => p["code"] == "en");
        Show("Choices", false);
        window.Title = Text("TitleText").Text = labels["title"];
        Text("WelcomeLabel").Text = labels["welcome"];
        Text("LanguageName").Text = labels["name"];
        for (int i = 0; i < packs.Length; ++i) {
            var item = (Button)Get<StackPanel>("Items").Children[i];
            item.Background = packs[i] == labels ? new SolidColorBrush(Color.FromRgb(52, 45, 80)) : Brushes.Transparent;
        }
        Btn("Next").Content = labels["next"];
        Text("BrowseLabel").Text = labels["browse"];
        AutomationProperties.SetName(Btn("Browse"), labels["browse"]);
        Text("MoveHint").Text = labels["move"];
        Text("SettingsHint").Text = labels["saved"];
        Text("FolderLabel").Text = labels["folder"];
        Check("Desktop").Content = labels["desktop"];
        Check("StartMenu").Content = labels["startmenu"];
        Text("Optional").Text = labels["optional"];
        Check("Counts").Content = labels["launch"];
        Text("CountsHint").Text = labels["launch_hint"];
        Check("Online").Content = labels["online"];
        Text("OnlineHint").Text = labels["online_hint"];
        Btn("Terms").Content = labels["terms"];
        Btn("Privacy").Content = labels["privacy"];
        Text("AgreeText").Text = labels["agree"];
        Check("Agree").IsChecked = false;
        AutomationProperties.SetName(Btn("Languages"), labels["language"] + " " + labels["name"]);
        AutomationProperties.SetName(Btn("Exit"), labels["close"]);
        AutomationProperties.SetName(Btn("Minimize"), labels["minimize"]);
        AutomationProperties.SetName(DirectoryBox, labels["folder"]);
    }

    void Document(string key)
    {
        Text("ReaderTitle").Text = key == "eula" ? labels["license"] : labels[key];
        var body = labels[key + "_body"];
        Text("Body").Text = body.Substring(body.IndexOf('\n') + 1).TrimStart();
        Go(Page.Reader);
        Get<ScrollViewer>("Scroll").ScrollToHome();
        Get<ScrollViewer>("Scroll").Focus();
    }

    void Go(Page target)
    {
        page = target;
        bool busy = page == Page.Installing;
        Show("Welcome", page == Page.Welcome);
        Show("Languages", page == Page.Welcome);
        Show("Choices", false);
        Show("Options", page == Page.Options);
        Show("Consent", page == Page.Options);
        Show("Reader", page == Page.Reader);
        Show("Status", busy || page == Page.Complete || page == Page.Error);
        Show("Progress", busy);
        Show("Back", page == Page.Options || page == Page.Reader || page == Page.Error || (page == Page.Complete && !reboot));
        Show("Next", !busy && page != Page.Reader);
        Btn("Exit").IsEnabled = !busy;
        Btn("Back").Content = page == Page.Complete ? labels["close"] : labels["back"];
        Btn("Next").Content = labels[page == Page.Options ? "install" : page == Page.Error ? "retry" :
                                page == Page.Complete ? (reboot ? "close" : "launch") : "next"];
        if (busy) {
            Text("StatusText").Text = labels["installing"];
            Text("Detail").Text = "";
        }
        Validate();
    }

    static string ConfigPath(string root) { return Path.Combine(root, ".local", "launcher_config.json"); }

    static bool SameFolder(string a, string b)
    {
        return a != null && b != null && String.Equals(a.TrimEnd('\\'), b.TrimEnd('\\'), StringComparison.OrdinalIgnoreCase);
    }

    static bool ContainsOtherFiles(string path)
    {
        return Directory.EnumerateFileSystemEntries(path).Any(f =>
            !String.Equals(Path.GetFileName(f), ".local", StringComparison.OrdinalIgnoreCase) || !Directory.Exists(f));
    }

    string SelectedFolder(string path)
    {
        // Respect an empty custom folder. Keep programs out of drive roots and shared folders.
        if (SameFolder(installed, path) || String.Equals(Path.GetFileName(path.TrimEnd('\\')), "VALKYRIA", StringComparison.OrdinalIgnoreCase))
            return path.TrimEnd('\\');
        try {
            if (SameFolder(path, Path.GetPathRoot(path)) || ContainsOtherFiles(path))
                return Path.Combine(path, "VALKYRIA");
        } catch (UnauthorizedAccessException) { }
          catch (IOException) { }
        return path;
    }

    string Location()
    {
        string raw = DirectoryBox.Text.Trim().TrimEnd('\\', '/');
        if (raw.Length < 4 || raw.Length > 210 || raw[1] != ':' || raw[2] != '\\' ||
            raw.IndexOfAny(Path.GetInvalidPathChars()) >= 0 || raw.Substring(2).Contains(":")) return null;
        var full = Path.GetFullPath(raw);
        if (!String.Equals(full, raw, StringComparison.OrdinalIgnoreCase)) return null;
        foreach (var part in full.Substring(3).Split('\\')) {
            if (String.IsNullOrWhiteSpace(part) || part.EndsWith(".") || part.EndsWith(" ") ||
                part.IndexOfAny(Path.GetInvalidFileNameChars()) >= 0) return null;
        }
        if (File.Exists(full)) return null;
        var parent = new DirectoryInfo(full);
        while (parent != null && !parent.Exists) parent = parent.Parent;
        if (parent == null) return null;
        var drive = new DriveInfo(Path.GetPathRoot(full));
        if (drive.DriveType != DriveType.Fixed && drive.DriveType != DriveType.Removable) return null;
        if (Directory.Exists(full)) {
            if ((File.GetAttributes(full) & FileAttributes.ReparsePoint) != 0) return null;
            if (!SameFolder(installed, full) && ContainsOtherFiles(full)) return null;
            var prefs = Path.Combine(full, ".local");
            if (Directory.Exists(prefs) && (File.GetAttributes(prefs) & FileAttributes.ReparsePoint) != 0) return null;
        }
        return full;
    }

    string Validate()
    {
        if (page != Page.Options) { Btn("Next").IsEnabled = true; return null; }
        string location = null;
        try { location = Location(); } catch (Exception) { }
        Btn("Next").IsEnabled = location != null && Check("Agree").IsChecked == true;
        Show("MoveHint", installed != null && location != null && !SameFolder(installed, location));
        Show("Error", location == null);
        Text("Error").Text = location == null ? labels["location"] : "";
        bool hasSettings = location != null && File.Exists(ConfigPath(location));
        Show("Sharing", location != null && !hasSettings);
        Show("SavedSettings", hasSettings);
        DirectoryBox.ToolTip = DirectoryBox.Text;
        return location;
    }

    void Back()
    {
        if (Get<Border>("Choices").IsVisible) { Show("Choices", false); return; }
        if (page == Page.Reader || page == Page.Error) Go(Page.Options);
        else if (page == Page.Options) Go(Page.Welcome);
        else if (page != Page.Installing) window.Close();
    }

    async void Next()
    {
        if (page == Page.Welcome) { Go(Page.Options); return; }
        if (page == Page.Error) { Go(Page.Options); return; }
        if (page == Page.Complete) {
            if (!reboot) {
                try {
                    Process.Start(new ProcessStartInfo(Path.Combine(destination, Launcher)) {
                        WorkingDirectory = destination, UseShellExecute = false
                    });
                } catch (Exception ex) {
                    MessageBox.Show(window, ex.Message, labels["title"], MessageBoxButton.OK, MessageBoxImage.Error);
                    return;
                }
            }
            window.Close();
            return;
        }
        if (page != Page.Options || Check("Agree").IsChecked != true) return;
        destination = Validate();
        if (destination == null) return;
        try {
            bool desktop = Check("Desktop").IsChecked == true, start = Check("StartMenu").IsChecked == true;
            bool fresh = Get<StackPanel>("Sharing").Visibility == Visibility.Visible;
            bool counts = Check("Counts").IsChecked == true, online = Check("Online").IsChecked == true;
            Go(Page.Installing);
            var accepted = DateTimeOffset.UtcNow.ToUnixTimeSeconds();
            int exit = await Task.Run(() => Install(destination, desktop, start));
            reboot = exit == 3010;
            if (exit != 0 && !reboot) throw new InvalidOperationException("Windows Installer · " + exit);
            if (fresh && !reboot) {
                try { SaveFirstRun(destination, accepted, counts, online); }
                catch (IOException) { /* Launcher will perform its own review. */ }
                catch (UnauthorizedAccessException) { }
            }
            Text("StatusText").Text = labels["complete"];
            Text("Detail").Text = reboot ? labels["reboot"] : destination;
            Go(Page.Complete);
        } catch (Exception ex) {
            Text("StatusText").Text = labels["failed"];
            Text("Detail").Text = ex.Message;
            Go(Page.Error);
        }
    }

    // Only after explicit consent and successful installation. Existing accounts
    // and saved preferences are always owned by the launcher.
    void SaveFirstRun(string root, long accepted, bool counts, bool online)
    {
        var config = ConfigPath(root);
        if (File.Exists(config)) return;
        var dir = Directory.CreateDirectory(Path.GetDirectoryName(config));
        if ((dir.Attributes & FileAttributes.ReparsePoint) != 0) return;
        var temp = Path.Combine(dir.FullName, Guid.NewGuid().ToString("N") + ".tmp");
        try {
            File.WriteAllText(temp, json.Serialize(new {
                agreement_language = labels["code"], agreement_russian = labels["code"] == "ru",
                agreement_revision = BuildInfo.Revision, agreement_accepted_at = accepted,
                share_launch_counts = counts, share_online = online
            }), new UTF8Encoding(false));
            File.Move(temp, config);
        } finally { if (File.Exists(temp)) File.Delete(temp); }
    }

    static void Extract(string resource, string path, string expected)
    {
        using (var source = Resource(resource))
        using (var file = new FileStream(path, FileMode.CreateNew, FileAccess.ReadWrite, FileShare.Read)) {
            source.CopyTo(file);
            file.Position = 0;
            using (var sha = SHA256.Create()) {
                if (BitConverter.ToString(sha.ComputeHash(file)).Replace("-", "").ToLowerInvariant() != expected)
                    throw new InvalidDataException(Path.GetFileName(path));
            }
        }
    }

    static bool UseAlternate(string product, string location, string root)
    {
        return String.Equals(product, BuildInfo.Product, StringComparison.OrdinalIgnoreCase) &&
               !SameFolder(location, root);
    }

    static int Install(string root, bool desktop, bool start)
    {
        var temp = Path.Combine(Path.GetTempPath(), "Valkyria-" + Guid.NewGuid().ToString("N"));
        var msi = Path.Combine(temp, "VALKYRIA.msi");
        var cab = Path.Combine(temp, "VALKYRIA.cab");
        Directory.CreateDirectory(temp);
        try {
            // A repair at a new path would leave a second copy of the old program.
            var product = Existing("Product");
            bool move = UseAlternate(product, Existing("Location"), root);
            bool repair = !move && String.Equals(product, BuildInfo.Product, StringComparison.OrdinalIgnoreCase);
            Extract(move ? "relocate" : "package", msi, move ? BuildInfo.MoveHash : BuildInfo.PackageHash);
            Extract("cabinet", cab, BuildInfo.CabinetHash);
            var parameters = "/i \"" + msi + "\" /qn /norestart INSTALLFOLDER=\"" + root +
                "\" DESKTOPLINK=" + (desktop ? "1" : "0") + " STARTLINK=" + (start ? "1" : "0") +
                (repair ? " REINSTALL=ALL REINSTALLMODE=amus" : "");
            using (var process = Process.Start(new ProcessStartInfo(Path.Combine(Environment.SystemDirectory, "msiexec.exe"), parameters) {
                UseShellExecute = false, CreateNoWindow = true
            })) {
                process.WaitForExit();
                return process.ExitCode;
            }
        } finally {
            try { File.Delete(msi); File.Delete(cab); Directory.Delete(temp); } catch (IOException) { } catch (UnauthorizedAccessException) { }
        }
    }

    [STAThread]
    static int Main(string[] args)
    {
        try {
            var app = new Application();
            var wizard = new Setup();
#if PREVIEW
            wizard.CheckScreens(args[0]);
            return 0;
#else
            return app.Run(wizard.window);
#endif
        } catch (Exception e) {
#if PREVIEW
            File.WriteAllText(Path.Combine(args[0], "error.txt"), e.ToString());
#else
            MessageBox.Show(e.Message, "VALKYRIA", MessageBoxButton.OK, MessageBoxImage.Error);
#endif
            return 1;
        }
    }
}
