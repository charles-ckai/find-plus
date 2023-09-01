using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common
{
	public static class Util
	{

		public static object GetPropInternalValue<T>(this object obj,string propName)
		{
			Type type = typeof(T);

			PropertyInfo propertyInfo = type.GetProperty(propName, BindingFlags.NonPublic | BindingFlags.Instance);

			if (propertyInfo != null)
			{
				return propertyInfo.GetValue(obj);
			}
			return null;
		}
	}
}
