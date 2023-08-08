using CommunityToolkit.Maui;
using find_plus.Data;
using find_plus.Pages;
using Microsoft.Extensions.Logging;
using Microsoft.JSInterop;
using Microsoft.Maui.Platform;
using Syncfusion.Blazor;
using Syncfusion.Licensing;
using System.Globalization;

namespace find_plus
{
    public static class MauiProgram
    {
        public static MauiApp CreateMauiApp()
        {
            SyncfusionLicenseProvider.RegisterLicense("MjYwNzU1M0AzMjMyMmUzMDJlMzBudjZ6Y1lmOG5YSjdOYUJBOVZkdWhxcXhSb1MyTURhWEd4RFVaM1lMLzQwPQ==;MjYwNzU1NEAzMjMyMmUzMDJlMzBUbCsyclhZUmo4VFZmNEZUVlpBWEh1VmREb2NTaDRMK0Q3VlFLZUJtK3M0PQ==");

            var builder = MauiApp.CreateBuilder();
            builder
                .UseMauiApp<App>()
                .UseMauiCommunityToolkit()
                .ConfigureFonts(fonts =>
                {
                    fonts.AddFont("OpenSans-Regular.ttf", "OpenSansRegular");
                });

            builder.Services.AddMauiBlazorWebView();

#if DEBUG
		builder.Services.AddBlazorWebViewDeveloperTools();
		//builder.Logging.AddDebug();
#endif
			builder.Services.AddLocalization();
			builder.Services.AddSingleton<ApplicationContext>();

			builder.Services.AddMemoryCache();

			builder.Services.AddSyncfusionBlazor();
            builder.Services.AddSingleton(typeof(ISyncfusionStringLocalizer), typeof(SyncfusionLocalizer));
			 
            var host = builder.Build();
			//Setting culture of the application
			//var jsInterop = host.Services.GetRequiredService<IJSRuntime>();
			//var result = jsInterop.InvokeAsync<string>("cultureInfo.get").Result;
			//CultureInfo culture;
			//if (result != null)
			//{
			//    culture = new CultureInfo(result);
			//}
			//else
			//{
			//    culture = new CultureInfo("en-US");
			//    jsInterop.InvokeVoidAsync("cultureInfo.set", "en-US").AsTask().Wait();
			//}
		var	culture = new CultureInfo("zh-CN");
			CultureInfo.DefaultThreadCurrentCulture = culture;
			CultureInfo.DefaultThreadCurrentUICulture = culture;


			return host;

        }
    }
}