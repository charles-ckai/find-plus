using System;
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
			Types = Assembly.GetExecutingAssembly().GetTypes().Where(x => x.IsAssignableFrom(typeof(ISearch)) && !x.IsAbstract && !x.IsInterface).ToList();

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

		public ISearch GetSearch(string extension)
		{

		}
	}
}
