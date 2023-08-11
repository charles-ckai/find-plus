using Syncfusion.SfSkinManager;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows;
using System.Windows.Controls;
using System.Windows.Markup;

namespace find_plus.Desktop.Views
{

	public class BaseView : UserControl, IDisposable
	{
		public BaseView()
		{
			//this.DefaultStyleKey = typeof(BaseView);
			//Theme = "Windows11Light";
		}

		public BaseView(string themename) : this()
		{
			SfSkinManager.SetTheme(this, new Theme() { ThemeName = themename });
		}

		public void Dispose()
		{
			// Dispose of unmanaged resources.
			Dispose(true);
			// Suppress finalization.
			GC.SuppressFinalize(this);
		}

		protected virtual void Dispose(bool disposing)
		{

		}
		/// <summary>
		///  Gets or sets the Theme view.
		/// </summary>
		public string Theme
		{
			get { return (string)GetValue(ThemeProperty); }
			set
			{
				SetValue(ThemeProperty, value);
				SfSkinManager.SetTheme(this, new Theme() { ThemeName = value });
			}
		}

		public static readonly DependencyProperty ThemeProperty =
			DependencyProperty.Register("Theme", typeof(object), typeof(BaseView), new PropertyMetadata("Windows11Light"));


	}
}
