using Avalonia;
using Avalonia.Controls;
using Avalonia.Markup.Xaml;
using Avalonia.Media;
using Avalonia.Media.Immutable;
using Avalonia.Styling;
using find_plus.Views;
using FluentAvalonia.Styling;
using FluentAvalonia.UI.Media;
using FluentAvalonia.UI.Windowing;
using System;
using System.Threading;
using System.Threading.Tasks;

namespace find_plus.Views
{
    public partial class MainWindow :  AppWindow
    {

#pragma warning disable CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public static AppWindow Instance { get; private set; }
#pragma warning restore CS8618 // 在退出构造函数时，不可为 null 的字段必须包含非 null 值。请考虑声明为可以为 null。
        public MainWindow()
        {

            AvaloniaXamlLoader.Load(this);
            Instance = this;
#pragma warning disable CS8602 // 解引用可能出现空引用。
#pragma warning disable CS8622 // 参数类型中引用类型的为 Null 性与目标委托不匹配(可能是由于为 Null 性特性)。
            Application.Current.ActualThemeVariantChanged += OnActualThemeVariantChanged;
#pragma warning restore CS8622 // 参数类型中引用类型的为 Null 性与目标委托不匹配(可能是由于为 Null 性特性)。
#pragma warning restore CS8602 // 解引用可能出现空引用。
            //SplashScreen = new MainAppSplashScreen(this);
            TitleBar.ExtendsContentIntoTitleBar = true;
            TitleBar.TitleBarHitTestType = TitleBarHitTestType.Complex;

#if DEBUG
            this.AttachDevTools();
#endif
        }
        protected override void OnOpened(EventArgs e)
        {
            base.OnOpened(e);

            var thm = ActualThemeVariant;
            if (IsWindows11 && thm != FluentAvaloniaTheme.HighContrastTheme)
            {
                TryEnableMicaEffect();
            }
        }
        private void OnActualThemeVariantChanged(object sender, EventArgs e)
        {
            if (IsWindows11)
            {
                if (ActualThemeVariant != FluentAvaloniaTheme.HighContrastTheme)
                {
                    TryEnableMicaEffect();
                }
                else
                {
                    ClearValue(BackgroundProperty);
                    ClearValue(TransparencyBackgroundFallbackProperty);
                }
            }
        }
        private void TryEnableMicaEffect()
        {
            return;
            // TransparencyBackgroundFallback = Brushes.Transparent;
            // TransparencyLevelHint = WindowTransparencyLevel.Mica;

            // The background colors for the Mica brush are still based around SolidBackgroundFillColorBase resource
            // BUT since we can't control the actual Mica brush color, we have to use the window background to create
            // the same effect. However, we can't use SolidBackgroundFillColorBase directly since its opaque, and if
            // we set the opacity the color become lighter than we want. So we take the normal color, darken it and 
            // apply the opacity until we get the roughly the correct color
            // NOTE that the effect still doesn't look right, but it suffices. Ideally we need access to the Mica
            // CompositionBrush to properly change the color but I don't know if we can do that or not
#pragma warning disable CS0162 // 检测到无法访问的代码
            if (ActualThemeVariant == ThemeVariant.Dark)
            {
                var color = this.TryFindResource("SolidBackgroundFillColorBase",
                    ThemeVariant.Dark, out var value) ? (Color2)(Avalonia.Media.Color)value : new Color2(32, 32, 32);

                color = color.LightenPercent(-0.8f);

                Background = new ImmutableSolidColorBrush(color, 0.9);
            }
            else if (ActualThemeVariant == ThemeVariant.Light)
            {
                // Similar effect here
                var color = this.TryFindResource("SolidBackgroundFillColorBase",
                    ThemeVariant.Light, out var value) ? (Color2)(Avalonia.Media.Color)value : new Color2(243, 243, 243);

                color = color.LightenPercent(0.5f);

                Background = new ImmutableSolidColorBrush(color, 0.9);
            }
#pragma warning restore CS0162 // 检测到无法访问的代码
        }

    }
}

//internal class MainAppSplashScreen : IApplicationSplashScreen
//{

//    public MainAppSplashScreen(MainWindow owner)
//    {
//        _owner = owner;
//    }

//    public string AppName { get; }
//    public IImage AppIcon { get; }
//    public object SplashScreenContent => new MainAppSplashContent();
//    public int MinimumShowTime => 2000;

//    public Action InitApp { get; set; }

//    public Task RunTasks(CancellationToken cancellationToken)
//    {
//        if (InitApp == null)
//            return Task.CompletedTask;

//        return Task.Run(InitApp, cancellationToken);
//    }

//    private MainWindow _owner;
//}
