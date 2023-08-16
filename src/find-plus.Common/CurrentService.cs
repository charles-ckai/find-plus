using System;
using System.Collections.Generic;
using System.Linq;
using System.Text;
using System.Threading.Tasks;

namespace find_plus.Common
{
	public class CurrentService:Singleton<CurrentService>
	{
		public IServiceProvider Services { get; set; }
	}
}
