using Syncfusion.SfSkinManager;
using System;
using System.Collections.Generic;
using System.ComponentModel;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Controls;
using System.Windows.Markup;

namespace find_plus.Desktop.Views
{
	[ContentProperty("Content")]
	[DefaultProperty("Content")]
	public class BaseControl:UserControl, IDisposable
	{
		public BaseControl()
		{
			this.DefaultStyleKey = typeof(BaseControl);
		}

		public BaseControl(string themename) : this()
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
	}
}
