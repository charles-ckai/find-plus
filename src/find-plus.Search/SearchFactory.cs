using find_plus.Common;
using System;
using System.Collections;
using System.Collections.Generic;
using System.Linq;
using System.Reflection;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Search
{
	public class SearchFactory
	{
		List<Type> Types = new List<Type>();
		public SearchFactory()
		{
			Types = Assembly.GetExecutingAssembly().GetTypes().Where(x => typeof(ISearch).IsAssignableFrom(x) && !x.IsAbstract && !x.IsInterface).ToList();

		}
		public List<string> GetSuportExtensions()
		{
			var lists=new List<string>();
            foreach (var type in Types)
            {
				var extensions= type.GetProperty(nameof(ISearch.Extensions))?.GetValue(null) as string[];
				if(extensions != null)
				{
					lists.AddRange(extensions);
				}

			}
			return lists;
        }

		public ISearch? GetSearch(string extension)
		{
			foreach (var type in Types)
			{
				var extensions = type.GetProperty(nameof(ISearch.Extensions))?.GetValue(null) as string[];
				if (extensions != null&&extensions.Contains(extension))
				{
					return CurrentService.Instance.Services.GetService(type) as ISearch;
					 
				}

			}
			return null;
		}
	}
}
