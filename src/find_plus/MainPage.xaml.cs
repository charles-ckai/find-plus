using Microsoft.JSInterop;
using System.Globalization;

namespace find_plus
{
    public partial class MainPage : ContentPage
    {

        public MainPage()
        {
            InitializeComponent();
            blazorWebView.Loaded += BlazorWebView_Loaded;
        }

        private async void BlazorWebView_Loaded(object sender, EventArgs e)
        {
			//var js = blazorWebView.Handler.MauiContext.Services.GetService<IJSRuntime>();
			//var result = await js.InvokeAsync<string>("get");
		}
    }
}