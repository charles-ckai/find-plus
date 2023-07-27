using Avalonia.Controls;
using Avalonia.Controls.Generators;
using Avalonia.Input;
using Avalonia.Markup.Xaml;
using Avalonia.ReactiveUI;
using Avalonia.VisualTree;
using find_plus.Controls;
using find_plus.ViewModels;

using ReactiveUI;
using System.Windows.Controls;
using ContentControl = Avalonia.Controls.ContentControl;

namespace find_plus.Views
{
    public partial class MainView : ReactiveUserControl<MainViewModel>
    {

        private  ContentControl _control;
        public MainView()
        {

            AvaloniaXamlLoader.Load(this);

            //this.WhenActivated(disposables =>
            //{
            //    _control = this.FindControl<ContentControl>("contentControl");
            //    WpfEmbed embedSample = new WpfEmbed(new MyUserControl());
            //    _control.Content = embedSample;

            //});
          

        }
    }
}