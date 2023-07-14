using ReactiveUI;
using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus
{
	public class ApplicationContext : IApplicationContext
	{
		private string currentDirectoryPath;
		/// <summary>
		/// 当前文件夹路径
		/// </summary>
		public string CurrentDirectoyPath
		{
			get { return currentDirectoryPath; }
			set
			{
				currentDirectoryPath = value;
				MessageBus.Current.SendMessage(this, "currentDirectoryPathChanged");
			}
		}

	}
}
