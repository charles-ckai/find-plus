using System;
using System.Collections.Generic;
using System.Globalization;
using System.Linq;
using System.Text;
using System.Threading.Tasks;
using System.Windows.Data;
using System.Windows;

namespace find_plus.Desktop.Common.Converter
{

	//
	// 摘要:
	//     BoolToVisibilityConverter
	public class BoolToNotVisibilityConverter : IValueConverter
	{
		//
		// 摘要:
		//     Converts Bool to Visibility.
		//
		// 参数:
		//   value:
		//     The value.
		//
		//   targetType:
		//     The target type.
		//
		//   parameter:
		//     The parameter.
		//
		//   culture:
		//     The culture.
		//
		// 返回结果:
		//     The visibility.
		public object Convert(object value, Type targetType, object parameter, CultureInfo culture)
		{
			if (value != null)
			{
				return (!(bool)value) ? Visibility.Visible : Visibility.Collapsed;
			}

			return Visibility.Visible;
		}

		
		public object ConvertBack(object value, Type targetType, object parameter, CultureInfo culture)
		{
			throw new NotImplementedException();
		}
	}

}
