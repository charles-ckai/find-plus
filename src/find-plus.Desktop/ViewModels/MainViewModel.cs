using CommunityToolkit.Mvvm.ComponentModel;
using CommunityToolkit.Mvvm.Input;
using CommunityToolkit.Mvvm.Messaging;
using find_plus.Desktop.Message;
using find_plus.Desktop.Models;
using find_plus.Desktop.Resources.Localization;
using find_plus.Desktop.Views;
using find_plus.Desktop.Views.Navi;
using Microsoft.Extensions.DependencyInjection;
using Microsoft.VisualBasic.ApplicationServices;
using Syncfusion.SfSkinManager;
using Syncfusion.Windows.Shared;
using System;
using System.Collections.Generic;
using System.Collections.ObjectModel;
using System.IO;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Navigation;

namespace find_plus.Desktop.ViewModels
{
	public partial class MainViewModel : ObservableObject
	{
        public MainViewModel()
        {
			Navigates = new ObservableCollection<NavigateIconInfo>(){ new NavigateIconInfo() {
			 index = 0,Tip=Resources.Localization.Resources.Explorer,Icon="Search"
			},
			new NavigateIconInfo() {
			 index = 1,Tip=Resources.Localization.Resources.Search,Icon="Search"
			}
			};
			NavSelectedItem= Navigates.First();
			Theme = "Windows11Light";
		}
		[ObservableProperty]
		private ObservableCollection<NavigateIconInfo>? navigates;

		/// <summary>
		/// 导航frame
		/// </summary>
		public static NavigationService NavigationService { get; set; }
		[ObservableProperty]
		private string? currentDirPath;

		[ObservableProperty]

		private NavigateIconInfo? navSelectedItem;

		[ObservableProperty]
		private string theme;


		partial void OnNavSelectedItemChanged(NavigateIconInfo? value)
		{
			if (value == null) return;
			switch(value.index)
			{
				case 0:
					if (string.IsNullOrWhiteSpace(currentDirPath) || !Directory.Exists(currentDirPath))
					{
						NavigationService.Navigate(App.Current.Services.GetRequiredService<OpenFolderView>());
						
					}
					else
					{
						NavigationService.Navigate(App.Current.Services.GetRequiredService<DirecotryTree>());
						

					}
					break;
				case 1:
					NavigationService.Navigate(App.Current.Services.GetRequiredService<SearchView>());
					break;
				default:
					throw new ArgumentOutOfRangeException(nameof(NavigateIconInfo));
			}
		}

		partial void OnCurrentDirPathChanged(string? value)
		{
			if (!string.IsNullOrWhiteSpace(currentDirPath))
				WeakReferenceMessenger.Default.Send(new CurrentPathChanged(currentDirPath));
		}

	
	}
}
