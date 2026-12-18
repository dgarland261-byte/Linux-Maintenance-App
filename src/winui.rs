//! Unpackaged WinUI 3 application. COM objects stay on the STA thread.
//! Only static UI strings enter XAML. Paths and diagnostic output are set
//! through native properties after loading the visual tree.
use crate::{
    checks::{CARDS, Check, Status},
    session::{Page, Session},
};
use std::{
    cell::RefCell,
    sync::atomic::{AtomicBool, Ordering},
};
static SMOKE_PASSED: AtomicBool = AtomicBool::new(false);
use windows::{
    Foundation::{TimeSpan, TypedEventHandler},
    Graphics::SizeInt32,
    Win32::UI::WindowsAndMessaging::{MB_ICONERROR, MessageBoxW},
    core::*,
};
use winui3::{
    ApartmentType, ChildClass, ChildClassImpl, Compose, CreateInstanceFn,
    Microsoft::UI::{
        Dispatching::{DispatcherQueue, DispatcherQueueTimer},
        Xaml::{
            Application, ApplicationInitializationCallback,
            Controls::{Button, TextBlock, TextBox, XamlControlsResources},
            FrameworkElement, IApplicationFactory, IApplicationFactory_Vtbl, IApplicationOverrides,
            IApplicationOverrides_Impl, LaunchActivatedEventArgs,
            Markup::{
                IXamlMetadataProvider, IXamlMetadataProvider_Impl, IXamlType, XamlReader,
                XmlnsDefinition,
            },
            RoutedEventHandler, Window,
            XamlTypeInfo::XamlControlsXamlMetaDataProvider,
        },
    },
    Windows::UI::Xaml::Interop::TypeName,
    bootstrap::{PackageDependency, WindowsAppSDKVersion},
};

pub fn alert(message: &str) {
    // SAFETY: both strings are NUL-terminated for the synchronous call.
    unsafe {
        let _ = MessageBoxW(
            None,
            &HSTRING::from(message),
            w!("Maintenance"),
            MB_ICONERROR,
        );
    }
}
fn smoke() -> bool {
    std::env::args_os().any(|s| s == "--smoke-test")
}
pub fn run() -> Result<()> {
    winui3::init_apartment(ApartmentType::SingleThreaded)?;
    let _runtime = PackageDependency::initialize_version(WindowsAppSDKVersion::V1_8)?;
    Application::Start(&ApplicationInitializationCallback::new(|_| {
        Compose::compose(Shell {
            provider: XamlControlsXamlMetaDataProvider::new()?,
        })?;
        Ok(())
    }))?;
    DESKTOP.with(|slot| slot.replace(None));
    if smoke() && !SMOKE_PASSED.load(Ordering::Relaxed) {
        std::process::exit(3);
    }
    Ok(())
}

// WinRT aggregation hooks required by winio-winui3's Compose implementation.
#[implement(IApplicationOverrides, IXamlMetadataProvider)]
struct Shell {
    provider: XamlControlsXamlMetaDataProvider,
}
impl ChildClassImpl for Shell_Impl {}
impl ChildClass for Shell {
    type BaseType = Application;
    type FactoryInterface = IApplicationFactory;
    fn create_interface_fn(v: &IApplicationFactory_Vtbl) -> CreateInstanceFn {
        v.CreateInstance
    }
    fn identity_vtable(outer: &mut Self::Outer) -> &mut &'static IInspectable_Vtbl {
        &mut outer.identity
    }
    fn ref_count(outer: &Self::Outer) -> &imp::WeakRefCount {
        &outer.count
    }
    fn into_outer(self) -> Self::Outer {
        Self::into_outer(self)
    }
}
impl IXamlMetadataProvider_Impl for Shell_Impl {
    fn GetXamlType(&self, t: &TypeName) -> Result<IXamlType> {
        self.provider.GetXamlType(t)
    }
    fn GetXamlTypeByFullName(&self, name: &HSTRING) -> Result<IXamlType> {
        self.provider.GetXamlTypeByFullName(name)
    }
    fn GetXmlnsDefinitions(&self) -> Result<Array<XmlnsDefinition>> {
        self.provider.GetXmlnsDefinitions()
    }
}
impl IApplicationOverrides_Impl for Shell_Impl {
    fn OnLaunched(&self, _: Ref<LaunchActivatedEventArgs>) -> Result<()> {
        self.base()?
            .cast::<Application>()?
            .Resources()?
            .MergedDictionaries()?
            .Append(&XamlControlsResources::new()?)?;
        let window = Window::new()?;
        window.SetTitle(h!("Maintenance"))?;
        window.AppWindow()?.Resize(SizeInt32 {
            Width: 1040,
            Height: 830,
        })?;
        let timer = DispatcherQueue::GetForCurrentThread()?.CreateTimer()?;
        timer.SetInterval(TimeSpan {
            Duration: 1_000_000,
        })?;
        timer.Tick(&TypedEventHandler::new(|_, _| dispatch(Action::Tick)))?;
        DESKTOP.with(|slot| {
            slot.replace(Some(Desktop {
                window: window.clone(),
                state: Session::default(),
                timer,
            }))
        });
        dispatch(Action::Go(Page::Home))?;
        window.Activate()?;
        if smoke() {
            dispatch(Action::Go(Page::Preview(Check::Memory)))?;
            dispatch(Action::Start)?;
        }
        Ok(())
    }
}
struct Desktop {
    window: Window,
    state: Session,
    timer: DispatcherQueueTimer,
}
thread_local! {static DESKTOP:RefCell<Option<Desktop>>=const{RefCell::new(None)};}
#[derive(Clone, Copy)]
enum Action {
    Go(Page),
    Theme,
    Start,
    Stop,
    Clear,
    Size(u64),
    Submit,
    Save,
    Tick,
}
fn dispatch(action: Action) -> Result<()> {
    DESKTOP.with(|slot| {
        let mut slot = slot.borrow_mut();
        let Some(desktop) = slot.as_mut() else {
            return Ok(());
        };
        desktop.apply(action)
    })
}

fn xml(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}
fn find<T: Interface>(root: &FrameworkElement, name: &str) -> Result<T> {
    root.FindName(&HSTRING::from(name))?.cast()
}
#[derive(Default)]
struct View {
    body: String,
    buttons: Vec<(String, Action)>,
    fields: Vec<(String, String)>,
}
impl View {
    fn bind(&mut self, a: Action) -> String {
        let id = format!("Control{}", self.buttons.len());
        self.buttons.push((id.clone(), a));
        id
    }
    fn button(&mut self, title: &str, a: Action, primary: bool) -> String {
        let id = self.bind(a);
        let style = if primary {
            r##"Background="#6244D9" Foreground="White""##
        } else {
            ""
        };
        format!(
            r#"<Button x:Name="{id}" Padding="18,10" CornerRadius="9" FontWeight="SemiBold" {style} Content="{title}"/>"#
        )
    }
    fn add(&mut self, label: &str, a: Action, primary: bool) {
        let button = self.button(label, a, primary);
        self.body.push_str(&button);
    }
    fn label(&mut self, value: &str, size: u32) {
        let name = format!("Value{}", self.fields.len());
        self.fields.push((name.clone(), value.into()));
        self.body.push_str(&format!(r#"<TextBlock x:Name="{name}" FontSize="{size}" TextWrapping="Wrap" IsTextSelectionEnabled="True"/>"#));
    }
    fn home(&mut self, s: &Session) {
        let run = self.bind(Action::Go(Page::Preview(Check::Report)));
        self.body.push_str(&format!(r##"
        <Grid CornerRadius="18" Height="204" Background="#342B87">
          <Image Source="ms-appx:///assets/alpine.png" Stretch="Fill"/>
          <StackPanel Margin="30,0" VerticalAlignment="Center" Spacing="10">
            <TextBlock Text="System overview" FontSize="32" Foreground="White" FontWeight="Bold"/>
            <TextBlock Text="Run five checks in one diagnostic report." Foreground="#E3E0FF" FontSize="15" TextWrapping="Wrap"/>
            <Button x:Name="{run}" Margin="0,10,0,0" CornerRadius="10" Padding="18,11" Background="White" Foreground="#48349F">
              <StackPanel Orientation="Horizontal" Spacing="12"><FontIcon Glyph="&#xE9D9;" FontSize="19"/><TextBlock Text="Run diagnostics" FontWeight="SemiBold"/></StackPanel>
            </Button>
          </StackPanel>
        </Grid>
        <Grid Margin="0,8,0,0"><TextBlock Text="Individual checks" FontSize="21" FontWeight="SemiBold"/>
          <TextBlock HorizontalAlignment="Right" VerticalAlignment="Center" Text="Read-only" FontWeight="SemiBold"/></Grid>
        <VariableSizedWrapGrid Orientation="Horizontal" ItemWidth="304" ItemHeight="157" MaximumRowsOrColumns="3">
        "##));
        let panel = if s.dark { "#202133" } else { "White" };
        for (i, key) in CARDS.into_iter().enumerate() {
            let id = self.bind(Action::Go(Page::Preview(key)));
            let (glyph, color) = [
                ("E7F8", "6551DB"),
                ("EDA2", "2374D5"),
                ("E950", "058778"),
                ("E83F", "208449"),
                ("E895", "CF7018"),
                ("E8B7", "D14B80"),
            ][i];
            let title = xml(key.name());
            let hint = s
                .history
                .iter()
                .find(|e| e.check == key)
                .map(|e| format!("{} · {}", e.result.status.label(), e.time))
                .unwrap_or_else(|| xml(key.hint()));
            self.body.push_str(&format!(r##"
            <Button x:Name="{id}" AutomationProperties.Name="{title}" Background="{panel}" CornerRadius="15" Width="292" Height="145" Padding="18" HorizontalContentAlignment="Stretch">
              <StackPanel Spacing="6">
                <Grid Margin="0,0,0,6"><Border Width="42" Height="42" Background="#16{color}" CornerRadius="12" HorizontalAlignment="Left"><FontIcon Glyph="&#x{glyph};" Foreground="#{color}" FontSize="21"/></Border>
                <FontIcon HorizontalAlignment="Right" Glyph="&#xE76C;" FontSize="13"/></Grid>
                <TextBlock Text="{title}" FontWeight="SemiBold" FontSize="18"/>
                <TextBlock Text="{hint}" Opacity="0.78"/>
              </StackPanel>
            </Button>"##));
        }
        self.body.push_str("</VariableSizedWrapGrid>");
        self.label("Checks run only when you ask.", 13);
    }
    fn page(&mut self, s: &Session) {
        match s.page {
            Page::Home => self.home(s),
            Page::History => {
                self.label("Session history", 26);
                self.label(
                    "The last 20 results stay in memory until you close the app or clear history.",
                    15,
                );
                if s.history.is_empty() {
                    self.label("No checks yet.", 16);
                } else {
                    self.add("Clear history", Action::Clear, false);
                }
                for (i, e) in s.history.iter().enumerate() {
                    self.add(
                        &format!(
                            "{}     {}  ·  {}",
                            e.time,
                            xml(e.check.name()),
                            e.result.status.label()
                        ),
                        Action::Go(Page::Detail(i)),
                        false,
                    );
                }
            }
            Page::Preview(k) => {
                self.label(k.name(), 27);
                self.label(k.scope(), 16);
                if k == Check::Report {
                    self.label(Check::Updates.scope(), 15);
                }
                if k == Check::Large {
                    self.label(
                        &format!(
                            "Home: {:?}  ·  Minimum size",
                            dirs::home_dir().unwrap_or_default()
                        ),
                        15,
                    );
                    self.body
                        .push_str(r#"<StackPanel Orientation="Horizontal" Spacing="6">"#);
                    for n in [100, 500, 1024] {
                        self.add(&format!("{n} MiB"), Action::Size(n), s.mib == n);
                    }
                    self.body.push_str("</StackPanel>");
                }
                self.label("Read-only · Nothing is saved or uploaded.", 14);
                self.add("Run check", Action::Start, true);
            }
            Page::Busy(k) => {
                self.label(k.name(), 26);
                self.body
                    .push_str(r#"<ProgressBar IsIndeterminate="True"/>"#);
                self.add("Cancel", Action::Stop, false);
            }
            Page::Detail(i) => {
                let e = &s.history[i];
                self.label(e.check.name(), 26);
                self.label(
                    &format!(
                        "{}   ·   {}   ·   {}",
                        e.time,
                        e.result.status.label(),
                        e.result.summary
                    ),
                    17,
                );
                if let Some(f) = e.result.usage {
                    self.body
                        .push_str(&format!(r#"<ProgressBar Value="{:.0}"/>"#, 100. * f));
                    self.label(&format!("{:.1}% used", 100. * f), 14);
                }
                if e.check == Check::Report {
                    self.add("Save report", Action::Go(Page::Save(i)), true);
                }
                self.add("Run again", Action::Go(Page::Preview(e.check)), false);
                self.label(&s.note, 15);
                self.label(&e.result.text, 15);
                return;
            }
            Page::Save(i) => {
                self.label("Save report", 26);
                self.body.push_str(
                    r#"<TextBox x:Name="Destination" Header="New local text file path"/>"#,
                );
                self.add("Review path", Action::Submit, true);
                self.add("Cancel", Action::Go(Page::Detail(i)), false);
            }
            Page::Confirm(i) => {
                self.label("Confirm new report", 26);
                self.label(&s.confirmation(i), 16);
                self.add("Create report", Action::Save, true);
                self.add("Cancel", Action::Go(Page::Detail(i)), false);
            }
        }
        if !s.note.is_empty() {
            self.label(&s.note, 15);
        }
    }
    fn render(mut self, s: &Session, window: &Window) -> Result<()> {
        self.page(s);
        let (theme, bg, bar) = if s.dark {
            ("Dark", "#141521", "#202133")
        } else {
            ("Light", "#F6F7FC", "White")
        };
        let nav = if matches!(s.page, Page::Busy(_)) {
            String::new()
        } else {
            let mut buttons = String::new();
            if s.page != Page::Home {
                buttons.push_str(&self.button("Overview", Action::Go(Page::Home), false));
            }
            if s.page != Page::History {
                buttons.push_str(&self.button("History", Action::Go(Page::History), false));
            }
            buttons.push_str(&self.button(
                if s.dark { "Light" } else { "Dark" },
                Action::Theme,
                false,
            ));
            buttons
        };
        let body = self.body;
        let xaml = format!(
            r##"<Grid xmlns="http://schemas.microsoft.com/winfx/2006/xaml/presentation" xmlns:x="http://schemas.microsoft.com/winfx/2006/xaml" Background="{bg}" RequestedTheme="{theme}">
        <Grid.RowDefinitions><RowDefinition Height="Auto"/><RowDefinition Height="*"/></Grid.RowDefinitions>
        <Grid Background="{bar}" Padding="20,14" ColumnSpacing="8">
            <Grid.ColumnDefinitions><ColumnDefinition Width="*"/><ColumnDefinition Width="Auto"/></Grid.ColumnDefinitions>
            <StackPanel Orientation="Horizontal" Spacing="12"><Border CornerRadius="10" Width="36" Height="36" Background="#6547DF"><FontIcon Glyph="&#xE9D9;" Foreground="White"/></Border>
            <TextBlock Text="Maintenance" FontWeight="Bold" FontSize="20" VerticalAlignment="Center"/></StackPanel>
            <StackPanel Grid.Column="1" Orientation="Horizontal" Spacing="8">{nav}</StackPanel>
        </Grid>
        <ScrollViewer Grid.Row="1" HorizontalScrollMode="Disabled" HorizontalScrollBarVisibility="Disabled">
          <StackPanel MaxWidth="912" Margin="20,24" Spacing="18">{body}</StackPanel>
        </ScrollViewer></Grid>"##
        );
        let root: FrameworkElement = XamlReader::Load(&HSTRING::from(xaml))?.cast()?;
        for (id, value) in self.fields {
            find::<TextBlock>(&root, &id)?.SetText(&HSTRING::from(value))?;
        }
        if matches!(s.page, Page::Save(_)) {
            find::<TextBox>(&root, "Destination")?.SetText(&HSTRING::from(&s.path))?;
        }
        for (id, action) in self.buttons {
            find::<Button>(&root, &id)?
                .Click(&RoutedEventHandler::new(move |_, _| dispatch(action)))?;
        }
        window.SetContent(&root)
    }
}
impl Desktop {
    fn apply(&mut self, action: Action) -> Result<()> {
        let s = &mut self.state;
        if matches!(s.page, Page::Save(_)) {
            let root = self.window.Content()?.cast::<FrameworkElement>()?;
            s.path = find::<TextBox>(&root, "Destination")?.Text()?.to_string();
        }
        match action {
            Action::Go(p) => s.go(p),
            Action::Theme => s.dark = !s.dark,
            Action::Start => {
                s.start();
                self.timer.Start()?;
            }
            Action::Stop => s.stop(),
            Action::Clear => s.history.clear(),
            Action::Size(n) => s.mib = n,
            Action::Submit => s.submit_path(),
            Action::Save => s.save(),
            Action::Tick => {
                if !s.poll() {
                    return Ok(());
                }
                if !matches!(s.page, Page::Busy(_)) {
                    self.timer.Stop()?;
                }
            }
        }
        View::default().render(s, &self.window)?;
        if smoke() && matches!(s.page, Page::Detail(_)) {
            if s.history[0].result.status != Status::Complete {
                std::process::exit(2);
            }
            SMOKE_PASSED.store(true, Ordering::Relaxed);
            Application::Current()?.Exit()?;
        }
        Ok(())
    }
}
