using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using find_plus.ViewModels;
using ReactiveUI;

namespace find_plus.Views
{
    public partial class MainView : ReactiveUserControl<MainViewModel>
    {
        public MainView()
        {
            this.WhenActivated(disposables =>
            {
            });
            AvaloniaXamlLoader.Load(this);
        }
    }
}